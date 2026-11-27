use core::ffi::c_void;
use lull_platform_api::{MediaProbe, PlatformEvent};
use parking_lot::Mutex;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

type OSStatus = i32;
type AudioObjectID = u32;
type CMIOObjectID = u32;

const K_AUDIO_OBJECT_SYSTEM_OBJECT: AudioObjectID = 1;
const K_CMIO_OBJECT_SYSTEM_OBJECT: CMIOObjectID = 1;

const FOURCC_DEVICES: u32 = u32::from_be_bytes(*b"dev#");
const FOURCC_STREAMS: u32 = u32::from_be_bytes(*b"stm#");
const FOURCC_RUNNING_SOMEWHERE: u32 = u32::from_be_bytes(*b"gone");
const FOURCC_SCOPE_GLOBAL: u32 = u32::from_be_bytes(*b"glob");
const FOURCC_SCOPE_INPUT: u32 = u32::from_be_bytes(*b"inpt");
const ELEMENT_MAIN: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy)]
struct AudioObjectPropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CMIOObjectPropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
}

type AudioPropertyListenerProc = extern "C" fn(
    object_id: AudioObjectID,
    num_addresses: u32,
    addresses: *const AudioObjectPropertyAddress,
    client_data: *mut c_void,
) -> OSStatus;

type CMIOPropertyListenerProc = extern "C" fn(
    object_id: CMIOObjectID,
    num_addresses: u32,
    addresses: *const CMIOObjectPropertyAddress,
    client_data: *mut c_void,
) -> OSStatus;

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(
        object_id: AudioObjectID,
        address: *const AudioObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        out_data_size: *mut u32,
    ) -> OSStatus;

    fn AudioObjectGetPropertyData(
        object_id: AudioObjectID,
        address: *const AudioObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        io_data_size: *mut u32,
        out_data: *mut c_void,
    ) -> OSStatus;

    fn AudioObjectAddPropertyListener(
        object_id: AudioObjectID,
        address: *const AudioObjectPropertyAddress,
        listener: AudioPropertyListenerProc,
        client_data: *mut c_void,
    ) -> OSStatus;
}

#[link(name = "CoreMediaIO", kind = "framework")]
extern "C" {
    fn CMIOObjectGetPropertyDataSize(
        object_id: CMIOObjectID,
        address: *const CMIOObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        out_data_size: *mut u32,
    ) -> OSStatus;

    fn CMIOObjectGetPropertyData(
        object_id: CMIOObjectID,
        address: *const CMIOObjectPropertyAddress,
        qualifier_data_size: u32,
        qualifier_data: *const c_void,
        data_size: u32,
        data_used: *mut u32,
        data: *mut c_void,
    ) -> OSStatus;

    fn CMIOObjectAddPropertyListener(
        object_id: CMIOObjectID,
        address: *const CMIOObjectPropertyAddress,
        listener: CMIOPropertyListenerProc,
        client_data: *mut c_void,
    ) -> OSStatus;
}

struct CallbackCtx {
    probe: Arc<MacMediaProbe>,
    tx: Sender<PlatformEvent>,
}

/// Hardware-level microphone & camera listener using CoreAudio and CoreMediaIO.
/// Reads only boolean running state (`DeviceIsRunningSomewhere`) — never captures audio/video.
pub struct MacMediaProbe {
    mic_active: AtomicBool,
    camera_active: AtomicBool,
    watched_audio_devices: Mutex<HashSet<AudioObjectID>>,
    watched_camera_devices: Mutex<HashSet<CMIOObjectID>>,
}

impl MacMediaProbe {
    pub fn new(event_tx: Sender<PlatformEvent>) -> Arc<Self> {
        let probe = Arc::new(Self {
            mic_active: AtomicBool::new(false),
            camera_active: AtomicBool::new(false),
            watched_audio_devices: Mutex::new(HashSet::new()),
            watched_camera_devices: Mutex::new(HashSet::new()),
        });

        probe.refresh_and_attach(event_tx);
        probe
    }

    fn refresh_and_attach(self: &Arc<Self>, tx: Sender<PlatformEvent>) {
        let ctx = Box::into_raw(Box::new(CallbackCtx {
            probe: Arc::clone(self),
            tx,
        })) as *mut c_void;

        // Subscribe to audio device hotplug changes.
        let sys_audio_addr = AudioObjectPropertyAddress {
            selector: FOURCC_DEVICES,
            scope: FOURCC_SCOPE_GLOBAL,
            element: ELEMENT_MAIN,
        };
        unsafe {
            AudioObjectAddPropertyListener(
                K_AUDIO_OBJECT_SYSTEM_OBJECT,
                &sys_audio_addr,
                audio_property_callback,
                ctx,
            );
        }

        // Subscribe to camera device hotplug changes.
        let sys_cmio_addr = CMIOObjectPropertyAddress {
            selector: FOURCC_DEVICES,
            scope: FOURCC_SCOPE_GLOBAL,
            element: ELEMENT_MAIN,
        };
        unsafe {
            CMIOObjectAddPropertyListener(
                K_CMIO_OBJECT_SYSTEM_OBJECT,
                &sys_cmio_addr,
                cmio_property_callback,
                ctx,
            );
        }

        self.attach_device_listeners(ctx);
        self.recompute_state();
    }

    fn attach_device_listeners(&self, ctx: *mut c_void) {
        let audio_ids = list_audio_input_devices();
        {
            let mut watched = self.watched_audio_devices.lock();
            let running_addr = AudioObjectPropertyAddress {
                selector: FOURCC_RUNNING_SOMEWHERE,
                scope: FOURCC_SCOPE_GLOBAL,
                element: ELEMENT_MAIN,
            };
            for id in audio_ids {
                if watched.insert(id) {
                    unsafe {
                        AudioObjectAddPropertyListener(
                            id,
                            &running_addr,
                            audio_property_callback,
                            ctx,
                        );
                    }
                }
            }
        }

        let cam_ids = list_camera_devices();
        {
            let mut watched = self.watched_camera_devices.lock();
            let running_addr = CMIOObjectPropertyAddress {
                selector: FOURCC_RUNNING_SOMEWHERE,
                scope: FOURCC_SCOPE_GLOBAL,
                element: ELEMENT_MAIN,
            };
            for id in cam_ids {
                if watched.insert(id) {
                    unsafe {
                        CMIOObjectAddPropertyListener(
                            id,
                            &running_addr,
                            cmio_property_callback,
                            ctx,
                        );
                    }
                }
            }
        }
    }

    fn recompute_state(&self) -> (bool, bool) {
        let mic = query_any_mic_running();
        let cam = query_any_camera_running();
        self.mic_active.store(mic, Ordering::Relaxed);
        self.camera_active.store(cam, Ordering::Relaxed);
        (mic, cam)
    }
}

extern "C" fn audio_property_callback(
    object_id: AudioObjectID,
    _num_addresses: u32,
    _addresses: *const AudioObjectPropertyAddress,
    client_data: *mut c_void,
) -> OSStatus {
    if client_data.is_null() {
        return 0;
    }
    let ctx = unsafe { &*(client_data as *const CallbackCtx) };
    if object_id == K_AUDIO_OBJECT_SYSTEM_OBJECT {
        ctx.probe.attach_device_listeners(client_data);
    }
    let (mic, cam) = ctx.probe.recompute_state();
    let _ = ctx.tx.send(PlatformEvent::MediaActivityChanged {
        mic_active: mic,
        camera_active: cam,
    });
    0
}

extern "C" fn cmio_property_callback(
    object_id: CMIOObjectID,
    _num_addresses: u32,
    _addresses: *const CMIOObjectPropertyAddress,
    client_data: *mut c_void,
) -> OSStatus {
    if client_data.is_null() {
        return 0;
    }
    let ctx = unsafe { &*(client_data as *const CallbackCtx) };
    if object_id == K_CMIO_OBJECT_SYSTEM_OBJECT {
        ctx.probe.attach_device_listeners(client_data);
    }
    let (mic, cam) = ctx.probe.recompute_state();
    let _ = ctx.tx.send(PlatformEvent::MediaActivityChanged {
        mic_active: mic,
        camera_active: cam,
    });
    0
}

fn list_audio_input_devices() -> Vec<AudioObjectID> {
    let addr = AudioObjectPropertyAddress {
        selector: FOURCC_DEVICES,
        scope: FOURCC_SCOPE_GLOBAL,
        element: ELEMENT_MAIN,
    };
    let mut size: u32 = 0;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            K_AUDIO_OBJECT_SYSTEM_OBJECT,
            &addr,
            0,
            std::ptr::null(),
            &mut size,
        )
    };
    if status != 0 || size == 0 {
        return Vec::new();
    }
    let count = (size as usize) / std::mem::size_of::<AudioObjectID>();
    let mut ids = vec![0u32; count];
    let mut io_size = size;
    let status = unsafe {
        AudioObjectGetPropertyData(
            K_AUDIO_OBJECT_SYSTEM_OBJECT,
            &addr,
            0,
            std::ptr::null(),
            &mut io_size,
            ids.as_mut_ptr() as *mut c_void,
        )
    };
    if status != 0 {
        return Vec::new();
    }

    ids.into_iter().filter(|&id| has_input_streams(id)).collect()
}

fn has_input_streams(device_id: AudioObjectID) -> bool {
    let addr = AudioObjectPropertyAddress {
        selector: FOURCC_STREAMS,
        scope: FOURCC_SCOPE_INPUT,
        element: ELEMENT_MAIN,
    };
    let mut size: u32 = 0;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(device_id, &addr, 0, std::ptr::null(), &mut size)
    };
    status == 0 && size > 0
}

fn query_any_mic_running() -> bool {
    let running_addr = AudioObjectPropertyAddress {
        selector: FOURCC_RUNNING_SOMEWHERE,
        scope: FOURCC_SCOPE_GLOBAL,
        element: ELEMENT_MAIN,
    };
    for id in list_audio_input_devices() {
        let mut is_running: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(
                id,
                &running_addr,
                0,
                std::ptr::null(),
                &mut size,
                (&mut is_running as *mut u32) as *mut c_void,
            )
        };
        if status == 0 && is_running != 0 {
            return true;
        }
    }
    false
}

fn list_camera_devices() -> Vec<CMIOObjectID> {
    let addr = CMIOObjectPropertyAddress {
        selector: FOURCC_DEVICES,
        scope: FOURCC_SCOPE_GLOBAL,
        element: ELEMENT_MAIN,
    };
    let mut size: u32 = 0;
    let status = unsafe {
        CMIOObjectGetPropertyDataSize(
            K_CMIO_OBJECT_SYSTEM_OBJECT,
            &addr,
            0,
            std::ptr::null(),
            &mut size,
        )
    };
    if status != 0 || size == 0 {
        return Vec::new();
    }
    let count = (size as usize) / std::mem::size_of::<CMIOObjectID>();
    let mut ids = vec![0u32; count];
    let mut used: u32 = 0;
    let status = unsafe {
        CMIOObjectGetPropertyData(
            K_CMIO_OBJECT_SYSTEM_OBJECT,
            &addr,
            0,
            std::ptr::null(),
            size,
            &mut used,
            ids.as_mut_ptr() as *mut c_void,
        )
    };
    if status != 0 {
        return Vec::new();
    }
    ids
}

fn query_any_camera_running() -> bool {
    let running_addr = CMIOObjectPropertyAddress {
        selector: FOURCC_RUNNING_SOMEWHERE,
        scope: FOURCC_SCOPE_GLOBAL,
        element: ELEMENT_MAIN,
    };
    for id in list_camera_devices() {
        let mut is_running: u32 = 0;
        let mut used: u32 = 0;
        let status = unsafe {
            CMIOObjectGetPropertyData(
                id,
                &running_addr,
                0,
                std::ptr::null(),
                std::mem::size_of::<u32>() as u32,
                &mut used,
                (&mut is_running as *mut u32) as *mut c_void,
            )
        };
        if status == 0 && is_running != 0 {
            return true;
        }
    }
    false
}

impl MediaProbe for MacMediaProbe {
    fn is_mic_active(&self) -> bool {
        let active = query_any_mic_running();
        self.mic_active.store(active, Ordering::Relaxed);
        active
    }

    fn is_camera_active(&self) -> bool {
        let active = query_any_camera_running();
        self.camera_active.store(active, Ordering::Relaxed);
        active
    }
}
