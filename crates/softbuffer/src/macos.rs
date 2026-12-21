use crate::pixels::Pixels;
use objc2::{rc::Retained, MainThreadMarker};
use objc2_app_kit::NSView;
use objc2_core_foundation::{CFRetained, CGPoint};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider,
    CGDataProviderDirectCallbacks, CGImage, CGImageAlphaInfo,
};
use objc2_quartz_core::{kCAGravityTopLeft, CALayer, CATransaction};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, MutexGuard};

type Result<T> = std::result::Result<T, &'static str>;

pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: NonZeroU32,
    pub height: NonZeroU32,
}

pub struct Context<D>(D);

impl<D> Context<D> {
    pub fn new(display: D) -> Result<Self> {
        Ok(Self(display))
    }
}

struct Frame {
    width: usize,
    height: usize,
    pixels: Arc<Pixels>,
    provider: CFRetained<CGDataProvider>,
    presented: Cell<bool>,
}

impl Frame {
    fn new(width: usize, height: usize) -> Result<Self> {
        let bytes = width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(4))
            .filter(|&n| n <= isize::MAX as usize)
            .ok_or("oversized surface")?;
        let pixels = Arc::new(Pixels::new(bytes / 4));
        let info = Arc::into_raw(pixels.clone()).cast_mut().cast();
        const CALLBACKS: CGDataProviderDirectCallbacks = CGDataProviderDirectCallbacks {
            version: 0,
            getBytePointer: Some(Pixels::acquire),
            releaseBytePointer: Some(Pixels::release),
            getBytesAtPosition: None,
            releaseInfo: Some(Pixels::dispose),
        };
        // The provider retains its own Arc across resizes and surface teardown.
        let Some(provider) =
            (unsafe { CGDataProvider::new_direct(info, bytes as i64, &CALLBACKS) })
        else {
            unsafe { Pixels::dispose(info) };
            return Err("could not create pixel provider");
        };
        Ok(Self {
            width,
            height,
            pixels,
            provider,
            presented: Cell::new(false),
        })
    }
}

pub struct Surface<D, W> {
    _display: PhantomData<D>,
    window: W,
    root: Retained<CALayer>,
    layer: Retained<CALayer>,
    rgb: CFRetained<CGColorSpace>,
    frame: Option<Frame>,
}

impl<D, W: HasWindowHandle> Surface<D, W> {
    pub fn new(_: &Context<D>, window: W) -> Result<Self> {
        let _main = MainThreadMarker::new().ok_or("AppKit requires the main thread")?;
        let handle = window
            .window_handle()
            .map_err(|_| "missing window handle")?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return Err("expected an AppKit window");
        };
        // The Winit handle supplies a live NSView on the AppKit thread.
        let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
        view.setWantsLayer(true);
        let root = unsafe { view.layer() }.ok_or("missing content layer")?;
        let rgb = unsafe { CGColorSpace::new_device_rgb() }.ok_or("missing RGB color space")?;
        // AppKit owns the root's transparency, clipping, corner radius and shadow.
        let layer = CALayer::new();
        layer.setAnchorPoint(CGPoint::new(0., 0.));
        layer.setGeometryFlipped(true);
        layer.setContentsGravity(unsafe { kCAGravityTopLeft });
        layer.setOpaque(false);
        root.addSublayer(&layer);
        Ok(Self {
            _display: PhantomData,
            window,
            root,
            layer,
            rgb,
            frame: None,
        })
    }

    pub fn window(&self) -> &W {
        &self.window
    }

    pub fn resize(&mut self, width: NonZeroU32, height: NonZeroU32) -> Result<()> {
        // Slint calls resize before every draw. Frame dimensions are physical
        // pixels already. Only layer geometry uses the native backing scale.
        let size = (width.get() as usize, height.get() as usize);
        if self
            .frame
            .as_ref()
            .is_none_or(|f| (f.width, f.height) != size)
        {
            self.frame = Some(Frame::new(size.0, size.1)?);
        }
        let bounds = self.root.bounds();
        let scale = self.root.contentsScale();
        if self.layer.frame() != bounds || self.layer.contentsScale() != scale {
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            self.layer.setFrame(bounds);
            self.layer.setContentsScale(scale);
            CATransaction::commit();
        }
        Ok(())
    }

    pub fn buffer_mut(&mut self) -> Result<Buffer<'_>> {
        let frame = self.frame.as_ref().ok_or("surface has no size")?;
        let pixels = frame.pixels.lock();
        #[cfg(feature = "metrics")]
        metrics::record(|m| {
            m.draws += 1;
            m.reused += u64::from(frame.presented.get());
        });
        Ok(Buffer {
            frame,
            pixels,
            layer: &self.layer,
            rgb: &self.rgb,
        })
    }
}

impl<D, W> Drop for Surface<D, W> {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}

pub struct Buffer<'a> {
    frame: &'a Frame,
    pixels: MutexGuard<'a, Arc<[u32]>>,
    layer: &'a CALayer,
    rgb: &'a CGColorSpace,
}

impl Deref for Buffer<'_> {
    type Target = [u32];
    fn deref(&self) -> &[u32] {
        &self.pixels
    }
}

impl DerefMut for Buffer<'_> {
    fn deref_mut(&mut self) -> &mut [u32] {
        #[cfg(feature = "metrics")]
        let previous = self.pixels.as_ptr();
        let pixels = Arc::make_mut(&mut *self.pixels);
        #[cfg(feature = "metrics")]
        if previous != pixels.as_ptr() {
            metrics::record(|m| m.copies += 1);
        }
        pixels
    }
}

impl Buffer<'_> {
    pub fn age(&self) -> u8 {
        // Empty damage drops the guard without presenting, retaining valid pixels.
        u8::from(self.frame.presented.get())
    }

    pub fn present_with_damage(self, _damage: &[Rect]) -> Result<()> {
        let frame = self.frame;
        #[cfg(feature = "metrics")]
        metrics::sample_glass(frame.width, frame.height, &self.pixels);
        // Quartz can call acquire synchronously. Never present under the lock.
        drop(self.pixels);
        // A new CGImage signals changed contents, but its provider and Slint's
        // premultiplied BGRA pixel storage survive. Keep Slint's per-pixel
        // alpha so only the glass, never the text, fades into the desktop.
        let image = unsafe {
            CGImage::new(
                frame.width,
                frame.height,
                8,
                32,
                frame.width * 4,
                Some(self.rgb),
                CGBitmapInfo::ByteOrder32Little
                    | CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0),
                Some(&frame.provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
        .ok_or("could not create software frame")?;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // CALayer.contents accepts a CGImage and retains it until replacement.
        unsafe { self.layer.setContents(Some(image.as_ref())) };
        CATransaction::commit();
        frame.presented.set(true);
        #[cfg(feature = "metrics")]
        metrics::record(|m| {
            m.presented += 1;
            if let [area] = _damage {
                m.partial += u64::from(
                    area.width.get() as usize != frame.width
                        || area.height.get() as usize != frame.height,
                );
            }
        });
        Ok(())
    }
}

/// Only enabled by the native benchmark, on the same thread as the surface.
#[cfg(feature = "metrics")]
pub mod metrics {
    use std::cell::Cell;
    #[derive(Default, Copy, Clone, Debug)]
    pub struct Counts {
        pub draws: u64,
        pub reused: u64,
        pub copies: u64,
        pub presented: u64,
        pub partial: u64,
    }
    thread_local! { static COUNTS: Cell<Counts> = Cell::default(); }
    // Capture only during the isolated appearance run. No readback, retained
    // frame or scan of the dashboard during CPU/footprint measurements.
    thread_local! { static GLASS: Cell<Option<[u8; 4]>> = const { Cell::new(None) }; }
    pub fn observe_glass() {
        GLASS.set(Some([0; 4]));
    }
    pub fn glass() -> [u8; 4] {
        GLASS.get().expect("enable appearance measurements")
    }
    pub(super) fn sample_glass(w: usize, h: usize, pixels: &[u32]) {
        if GLASS.get().is_none() || w < 160 || h < w / 2 {
            return;
        }
        let pos = |p: usize| (p * w + 160) / 320;
        let alpha = |x: usize, y: usize| (pixels[y * w + x] >> 24) as u8;
        let mut ink = 0;
        for y in pos(68)..pos(94) {
            for x in pos(105)..pos(188) {
                ink = ink.max(alpha(x, y));
            }
        }
        GLASS.set(Some([
            alpha(0, 0),
            alpha(pos(170), pos(8)),
            // One card may be under the pointer and use the hover tint.
            alpha(pos(100), pos(72)).min(alpha(pos(100), pos(138))),
            ink,
        ]));
    }
    pub(super) fn record(update: impl FnOnce(&mut Counts)) {
        let mut counts = take();
        update(&mut counts);
        COUNTS.set(counts);
    }
    pub fn take() -> Counts {
        COUNTS.take()
    }
}
