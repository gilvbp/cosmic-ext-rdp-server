//! EGFX/H.264 frame delivery integration.
//!
//! Bridges the `ironrdp-egfx` Graphics Pipeline Extension with our
//! `GstEncoder` H.264 pipeline, enabling 10-50x bandwidth reduction
//! over raw bitmap delivery.
//!
//! # Architecture
//!
//! Three components share state via `SharedEgfx` (`Arc<Mutex<EgfxInner>>`):
//!
//! - The upstream [`GfxDvcBridge`] – wraps `GraphicsPipelineServer` as a
//!   `DvcProcessor` inside the DRDYNVC static virtual channel. Handles
//!   client↔server EGFX messages (capability negotiation, frame acks).
//!
//! - [`EgfxController`] – public handle used by `LiveDisplayUpdates` to
//!   check readiness, send H.264 frames, and resize the surface.
//!
//! - [`CosmicGfxFactory`] – implements [`GfxServerFactory`] to create
//!   the bridge/handler and receive the server event sender.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use ironrdp_dvc::encode_dvc_messages;
use ironrdp_egfx::pdu::{Avc420Region, CapabilitiesAdvertisePdu, CapabilitySet};
use ironrdp_egfx::server::{GraphicsPipelineHandler, GraphicsPipelineServer};
use ironrdp_server::{
    EgfxServerMessage, GfxDvcBridge, GfxServerFactory, GfxServerHandle, ServerEvent,
    ServerEventSender,
};
use ironrdp_svc::{ChannelFlags, SvcMessage};
use tokio::sync::mpsc;

/// H.264 quantization parameter for EGFX AVC420 regions.
/// Lower = better quality (18-23 is typical for RDP).
const EGFX_QP: u8 = 22;

/// ServerEvent::Egfx writes directly to the static DRDYNVC channel. Add the
/// negotiated dynamic channel ID and split large video messages just as
/// IronRDP does for responses returned by the bridge's process() method.
fn drain_channel(server: &mut GraphicsPipelineServer) -> Option<Vec<SvcMessage>> {
    let channel_id = server.channel_id()?;
    match encode_dvc_messages(
        channel_id,
        server.drain_output(),
        ChannelFlags::SHOW_PROTOCOL,
    ) {
        Ok(messages) => Some(messages),
        Err(e) => {
            tracing::error!(channel_id, ?e, "EGFX: failed to frame dynamic channel data");
            None
        }
    }
}

/// Maximum number of unacknowledged EGFX frames before we start dropping.
/// This provides application-level backpressure independent of the upstream
/// `should_backpressure()` which is ineffective when `ack_suspended` is true
/// (common with Windows mstsc sending `queue_depth = 0xFFFFFFFF`).
const MAX_PENDING_FRAMES: u32 = 10;

/// Shared inner state between the GFX handler, controller, and factory.
struct EgfxInner {
    /// Shared handle to the `GraphicsPipelineServer` (same one inside `GfxDvcBridge`).
    server_handle: Option<GfxServerHandle>,
    surface_id: Option<u16>,
    event_tx: Option<mpsc::UnboundedSender<ServerEvent>>,
    /// Set `true` after `resize()` so the encoder forces an IDR keyframe
    /// on the next frame, ensuring the client can decode immediately.
    needs_keyframe: bool,
    /// Number of EGFX frames sent but not yet acknowledged by the client.
    /// Used for application-level backpressure when `ack_suspended` disables
    /// the upstream backpressure mechanism.
    pending_frames: Arc<AtomicU32>,
}

/// Thread-safe shared EGFX state.
type SharedEgfx = Arc<Mutex<EgfxInner>>;

/// Lock the shared state, logging a warning if the mutex was poisoned.
fn lock_shared(shared: &SharedEgfx) -> std::sync::MutexGuard<'_, EgfxInner> {
    shared.lock().unwrap_or_else(|e| {
        tracing::warn!("EGFX: mutex was poisoned, recovering (possible inconsistency)");
        e.into_inner()
    })
}

// --------------- GFX Handler (capability callbacks) ---------------

/// IronRDP calls these methods while the bridge holds the server mutex.
/// Callbacks must never lock the server again or acquire the controller lock.
/// Only the acknowledgement counter is shared with the frame sender.
struct CosmicGfxHandler {
    pending_frames: Arc<AtomicU32>,
}

impl GraphicsPipelineHandler for CosmicGfxHandler {
    fn capabilities_advertise(&mut self, _pdu: &CapabilitiesAdvertisePdu) {
        tracing::debug!("EGFX: client advertised capabilities");
    }

    fn on_ready(&mut self, negotiated: &CapabilitySet) {
        tracing::info!(?negotiated, "EGFX: channel ready");
    }

    fn on_frame_ack(&mut self, frame_id: u32, queue_depth: u32) {
        tracing::trace!(frame_id, queue_depth, "EGFX: frame acknowledged");
        // Tolerate late acknowledgements after a reset. Rust 1.90 still uses fetch_update.
        #[allow(deprecated)]
        let _ = self
            .pending_frames
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                Some(n.saturating_sub(1))
            });
    }
}

// --------------- Controller (public handle) ---------------

/// Public handle for the display handler to query EGFX state and send
/// H.264 frames through the DVC channel.
///
/// Cloning is cheap (wraps `Arc<Mutex<..>>`), allowing the controller
/// to be shared between `LiveDisplay` (for `request_layout`) and
/// `LiveDisplayUpdates` (for frame delivery).
#[derive(Clone)]
pub struct EgfxController {
    shared: SharedEgfx,
}

impl EgfxController {
    /// Take and clear the `needs_keyframe` flag.
    ///
    /// Returns `true` if a keyframe should be forced (e.g. after resize),
    /// and resets the flag to `false`.
    #[must_use]
    pub fn take_needs_keyframe(&self) -> bool {
        let mut inner = lock_shared(&self.shared);
        std::mem::take(&mut inner.needs_keyframe)
    }

    /// Read the actual capabilities of the current connection.
    #[must_use]
    pub fn can_send_avc420(&self) -> bool {
        let inner = lock_shared(&self.shared);
        inner.server_handle.as_ref().is_some_and(|handle| {
            let server = handle.lock().expect("GfxServerHandle mutex poisoned");
            server.is_ready() && server.supports_avc420()
        })
    }

    /// Whether the EGFX channel is backpressured.
    ///
    /// Returns `true` when too many frames are pending acknowledgment,
    /// indicating that the caller should skip encoding to avoid wasting
    /// CPU/GPU resources on frames that would be dropped.
    #[must_use]
    pub fn is_backpressured(&self) -> bool {
        let inner = lock_shared(&self.shared);
        inner.pending_frames.load(Ordering::Relaxed) >= MAX_PENDING_FRAMES
    }

    /// Send an H.264 frame through the EGFX channel.
    ///
    /// Locks the shared state, calls `send_avc420_frame` on the
    /// `GraphicsPipelineServer`, drains the output PDUs, and sends
    /// them via `ServerEvent::Egfx`.
    ///
    /// Returns `true` if the frame was queued successfully, `false` if
    /// the channel is not ready, backpressure is active, or the event
    /// sender is not configured.
    #[allow(clippy::cast_possible_truncation)]
    pub fn send_frame(&self, h264_data: &[u8], width: u16, height: u16, timestamp_ms: u32) -> bool {
        let mut inner = lock_shared(&self.shared);

        let Some(ref event_tx) = inner.event_tx else {
            tracing::warn!("EGFX: cannot send frame, event sender not configured");
            return false;
        };
        let event_tx = event_tx.clone();
        let pending = Arc::clone(&inner.pending_frames);

        // Application-level backpressure: skip when too many frames are
        // unacknowledged.  This catches cases where the upstream
        // `should_backpressure()` is ineffective (ack_suspended = true).
        if pending.load(Ordering::Relaxed) >= MAX_PENDING_FRAMES {
            tracing::trace!("EGFX: app-level backpressure, dropping frame");
            return false;
        }

        let Some(server_handle) = inner.server_handle.clone() else {
            return false;
        };
        let mut server = server_handle
            .lock()
            .expect("GfxServerHandle mutex poisoned");
        if !server.is_ready() || !server.supports_avc420() || server.should_backpressure() {
            return false;
        }

        // Send ResetGraphics, CreateSurface and MapSurface with the first frame,
        // after the bridge has returned its capability confirmation.
        let surface_id = match inner.surface_id {
            Some(id) => id,
            None => {
                let Some(id) = server.create_surface(width, height) else {
                    return false;
                };
                if !server.map_surface_to_output(id, 0, 0) {
                    return false;
                }
                inner.surface_id = Some(id);
                tracing::info!(id, width, height, "EGFX: created surface for first frame");
                id
            }
        };

        let region = Avc420Region::full_frame(width, height, EGFX_QP);
        let regions = [region];

        // Pass raw Annex B H.264 data directly. FreeRDP's OpenH264 decoder
        // expects Annex B (start-code prefixed: 0x00000001), NOT AVC
        // (length-prefixed). Converting via annex_b_to_avc() causes
        // DecodeFrame2 to fail with state 0x0004.
        let Some(frame_id) =
            server.send_avc420_frame(surface_id, h264_data, &regions, timestamp_ms)
        else {
            return false;
        };

        let Some(messages) = drain_channel(&mut server) else {
            return false;
        };

        pending.fetch_add(1, Ordering::Relaxed);
        drop(server);

        tracing::trace!(frame_id, "EGFX: sending H.264 frame");

        if event_tx
            .send(ServerEvent::Egfx(EgfxServerMessage::SendMessages {
                messages,
            }))
            .is_err()
        {
            tracing::warn!("EGFX: event channel closed, cannot send frame");
            return false;
        }

        true
    }

    /// Resize the EGFX surface.
    ///
    /// Deletes the old surface, sends `ResetGraphics`, creates a new
    /// surface at the new dimensions, and maps it to output.
    pub fn resize(&self, width: u16, height: u16) {
        let mut inner = lock_shared(&self.shared);

        let Some(event_tx) = inner.event_tx.clone() else {
            return;
        };
        let Some(server_handle) = inner.server_handle.clone() else {
            return;
        };
        let mut server = server_handle
            .lock()
            .expect("GfxServerHandle mutex poisoned");
        if !server.is_ready() || !server.supports_avc420() {
            return;
        }
        inner.needs_keyframe = true;
        inner.surface_id = None;
        server.resize(width, height);

        if let Some(surface_id) = server.create_surface(width, height) {
            server.map_surface_to_output(surface_id, 0, 0);
            inner.surface_id = Some(surface_id);
            tracing::info!(surface_id, width, height, "EGFX: resized surface");
        } else {
            tracing::error!(width, height, "EGFX: failed to create surface after resize");
        }

        let Some(messages) = drain_channel(&mut server) else {
            return;
        };

        drop(server);

        let _ = event_tx.send(ServerEvent::Egfx(EgfxServerMessage::SendMessages {
            messages,
        }));
    }
}

// --------------- GFX Factory ---------------

/// Factory that creates EGFX graphics pipeline components per connection.
///
/// Implements [`GfxServerFactory`] (required by upstream's builder) and
/// [`ServerEventSender`] (to receive the event channel after construction).
pub struct CosmicGfxFactory {
    shared: SharedEgfx,
}

impl GfxServerFactory for CosmicGfxFactory {
    fn build_gfx_handler(&self) -> Box<dyn GraphicsPipelineHandler> {
        Box::new(CosmicGfxHandler {
            pending_frames: Arc::new(AtomicU32::new(0)),
        })
    }

    fn build_server_with_handle(&self) -> Option<(GfxDvcBridge, GfxServerHandle)> {
        let pending_frames = Arc::new(AtomicU32::new(0));
        let handler = Box::new(CosmicGfxHandler {
            pending_frames: Arc::clone(&pending_frames),
        });
        let server = GraphicsPipelineServer::new(handler);
        let handle: GfxServerHandle = Arc::new(Mutex::new(server));
        let bridge = GfxDvcBridge::new(Arc::clone(&handle));

        // Attach the handle and reset state together. Display::updates() is
        // invoked later and must not drop this newly attached handle.
        let mut inner = lock_shared(&self.shared);
        inner.server_handle = Some(Arc::clone(&handle));
        inner.surface_id = None;
        inner.needs_keyframe = true;
        inner.pending_frames = pending_frames;

        Some((bridge, handle))
    }
}

impl ServerEventSender for CosmicGfxFactory {
    fn set_sender(&mut self, sender: mpsc::UnboundedSender<ServerEvent>) {
        let mut inner = lock_shared(&self.shared);
        inner.event_tx = Some(sender);
        tracing::info!("EGFX: event sender configured");
    }
}

// --------------- Public Factory Function ---------------

/// Create the EGFX components.
///
/// Returns:
/// - A [`CosmicGfxFactory`] to pass to `RdpServer::builder().with_gfx_factory()`
/// - An [`EgfxController`] for the display handler to send frames
///
/// The factory creates a fresh `GfxDvcBridge` + `GraphicsPipelineServer` for
/// each RDP connection via [`GfxServerFactory::build_server_with_handle()`].
pub fn create_egfx() -> (CosmicGfxFactory, EgfxController) {
    let shared: SharedEgfx = Arc::new(Mutex::new(EgfxInner {
        server_handle: None,
        surface_id: None,
        event_tx: None,
        needs_keyframe: false,
        pending_frames: Arc::new(AtomicU32::new(0)),
    }));

    let factory = CosmicGfxFactory {
        shared: Arc::clone(&shared),
    };

    let controller = EgfxController { shared };

    (factory, controller)
}

#[cfg(test)]
mod tests {
    use super::*;

    use ironrdp_core::{decode, encode_vec};
    use ironrdp_dvc::DvcProcessor;
    use ironrdp_dvc::pdu::{DrdynvcDataPdu, DrdynvcServerPdu};
    use ironrdp_egfx::pdu::{CapabilitiesV8Flags, CapabilitiesV81Flags, GfxPdu};

    fn negotiate(bridge: &mut GfxDvcBridge, cap: CapabilitySet) {
        bridge.start(1).unwrap();
        let pdu = GfxPdu::CapabilitiesAdvertise(CapabilitiesAdvertisePdu(vec![cap]));
        let confirm = bridge.process(1, &encode_vec(&pdu).unwrap()).unwrap();
        assert!(!confirm.is_empty());
    }

    #[test]
    fn create_egfx_returns_factory_and_controller() {
        let (_factory, controller) = create_egfx();
        assert!(!controller.can_send_avc420());
    }

    #[test]
    fn negotiate_and_send_without_reentering_the_bridge_lock() {
        let (mut factory, controller) = create_egfx();
        let (tx, mut rx) = mpsc::unbounded_channel();
        factory.set_sender(tx);
        let (mut bridge, handle) = factory.build_server_with_handle().unwrap();
        let (done, signal) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            negotiate(
                &mut bridge,
                CapabilitySet::V8_1 {
                    flags: CapabilitiesV81Flags::AVC420_ENABLED,
                },
            );
            done.send(bridge).unwrap();
        });
        let mut bridge = signal
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        assert!(controller.can_send_avc420());
        assert_eq!(handle.lock().unwrap().surface_ids().count(), 0);
        assert!(controller.send_frame(&[0, 0, 1, 0x65], 640, 480, 0));
        assert_eq!(handle.lock().unwrap().surface_ids().count(), 1);
        assert!(matches!(rx.try_recv(), Ok(ServerEvent::Egfx(_))));
        bridge.close(1);
        assert!(!controller.can_send_avc420());
    }

    #[test]
    fn first_frame_and_resize_are_framed_on_the_negotiated_channel() {
        let (mut factory, controller) = create_egfx();
        let (tx, mut rx) = mpsc::unbounded_channel();
        factory.set_sender(tx);
        let (mut bridge, _) = factory.build_server_with_handle().unwrap();
        negotiate(
            &mut bridge,
            CapabilitySet::V8_1 {
                flags: CapabilitiesV81Flags::AVC420_ENABLED,
            },
        );
        let mut sample = vec![0, 0, 1, 0x65];
        sample.extend((0..5000u32).flat_map(u32::to_le_bytes));
        assert!(controller.send_frame(&sample, 640, 480, 0));
        controller.resize(800, 600);
        let mut split = false;
        for _ in 0..2 {
            let Ok(ServerEvent::Egfx(EgfxServerMessage::SendMessages { messages })) = rx.try_recv()
            else {
                panic!("missing graphics messages")
            };
            assert!(!messages.is_empty());
            for message in messages {
                let raw = message.encode_unframed_pdu().unwrap();
                let DrdynvcServerPdu::Data(data) = decode(&raw).unwrap() else {
                    panic!("missing DRDYNVC data header")
                };
                assert_eq!(data.channel_id(), 1);
                split |= matches!(data, DrdynvcDataPdu::DataFirst(_));
            }
        }
        assert!(split, "large frames need DRDYNVC fragmentation");
    }

    #[test]
    fn new_connection_drops_old_surface_and_respects_non_avc_clients() {
        let (factory, controller) = create_egfx();
        let (mut old, _) = factory.build_server_with_handle().unwrap();
        negotiate(
            &mut old,
            CapabilitySet::V8_1 {
                flags: CapabilitiesV81Flags::AVC420_ENABLED,
            },
        );
        assert!(controller.can_send_avc420());
        let (mut next, _) = factory.build_server_with_handle().unwrap();
        assert!(!controller.can_send_avc420());
        negotiate(
            &mut next,
            CapabilitySet::V8 {
                flags: CapabilitiesV8Flags::empty(),
            },
        );
        assert!(!controller.can_send_avc420());
    }
}
