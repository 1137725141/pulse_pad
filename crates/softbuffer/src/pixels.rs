use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, MutexGuard};

/// CoreGraphics can acquire a pointer at transaction commit and release it on
/// another thread. Each outstanding read pins *its* generation. The next write
/// normally owns the slice exclusively and only copies if a reader is late.
pub(crate) struct Pixels {
    len: usize,
    current: Mutex<Arc<[u32]>>,
}

impl Pixels {
    pub fn new(len: usize) -> Self {
        Self {
            len,
            current: Mutex::new(std::iter::repeat_n(0, len).collect()),
        }
    }

    pub fn lock(&self) -> MutexGuard<'_, Arc<[u32]>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    // The provider owns one strong reference to Pixels, valid throughout
    // these callbacks. No lock or borrowed Rust reference crosses the ABI.
    pub unsafe extern "C-unwind" fn acquire(info: *mut c_void) -> *const c_void {
        let pixels = unsafe { &*info.cast::<Self>() };
        Arc::into_raw(Arc::clone(&pixels.lock())).cast()
    }

    pub unsafe extern "C-unwind" fn release(info: *mut c_void, data: NonNull<c_void>) {
        let pixels = unsafe { &*info.cast::<Self>() };
        // Paired with acquire. All generations have the same immutable length.
        let slice = std::ptr::slice_from_raw_parts(data.as_ptr().cast::<u32>(), pixels.len);
        unsafe { drop(Arc::from_raw(slice)) };
    }

    pub unsafe extern "C-unwind" fn dispose(info: *mut c_void) {
        // Paired with Arc::into_raw at provider creation, after the last read.
        unsafe { drop(Arc::from_raw(info.cast::<Self>())) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_place_paint_preserves_clean_pixels_and_outstanding_reads() {
        let pixels = Arc::new(Pixels::new(16));
        let info = Arc::into_raw(pixels.clone()).cast_mut().cast();
        let first = pixels.lock().as_ptr();
        Arc::make_mut(&mut pixels.lock())[2] = 17;
        assert_eq!(pixels.lock().as_ptr(), first);
        // Simulate a delayed Quartz read while the next frame is painted.
        unsafe {
            let read = NonNull::new(Pixels::acquire(info).cast_mut()).unwrap();
            assert_eq!(read.as_ptr().cast::<u32>().cast_const(), first);
            Arc::make_mut(&mut pixels.lock())[3] = 42;
            assert_eq!(*read.as_ptr().cast::<u32>().add(3), 0);
            assert_eq!(&pixels.lock()[2..4], &[17, 42]);
            Pixels::release(info, read);
            let next = pixels.lock().as_ptr();
            let read = NonNull::new(Pixels::acquire(info).cast_mut()).unwrap();
            Pixels::release(info, read);
            Arc::make_mut(&mut pixels.lock())[2] = 99;
            assert_eq!(pixels.lock().as_ptr(), next);
            Pixels::dispose(info);
        }
        assert_eq!(Arc::strong_count(&pixels), 1);
    }
}
