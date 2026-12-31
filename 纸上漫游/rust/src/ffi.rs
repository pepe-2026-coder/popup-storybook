//! Small C ABI for embedding the read-only decoder. Handles belong to one thread.
use super::*;
use std::{
    ffi::{c_char, CStr},
    panic::{catch_unwind, AssertUnwindSafe},
    ptr,
};
#[repr(C)]
pub struct PbookBytes {
    ptr: *mut u8,
    len: usize,
}
impl PbookBytes {
    fn take(bytes: Vec<u8>) -> Self {
        let len = bytes.len();
        Self {
            ptr: Box::into_raw(bytes.into_boxed_slice()) as *mut u8,
            len,
        }
    }
    fn empty() -> Self {
        Self {
            ptr: ptr::null_mut(),
            len: 0,
        }
    }
}
thread_local! {static ERROR:std::cell::RefCell<String>=const{std::cell::RefCell::new(String::new())};}
fn guarded<T>(f: impl FnOnce() -> Result<T>, fallback: T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(x)) => x,
        failure => {
            ERROR.with(|e| {
                *e.borrow_mut() = match failure {
                    Ok(Err(err)) => format!("{err:#}"),
                    _ => "解码失败".to_owned(),
                }
            });
            fallback
        }
    }
}
#[no_mangle]
pub extern "C" fn pbook_error() -> PbookBytes {
    ERROR.with(|s| PbookBytes::take(s.borrow().as_bytes().to_vec()))
}
#[no_mangle]
pub unsafe extern "C" fn pbook_open(path: *const c_char) -> *mut Decoder {
    guarded(
        || {
            ensure!(!path.is_null(), "路径为空");
            let file = unsafe { CStr::from_ptr(path) }.to_str()?;
            Ok(Box::into_raw(Box::new(Decoder::open(Path::new(file))?)))
        },
        ptr::null_mut(),
    )
}
#[no_mangle]
pub unsafe extern "C" fn pbook_detail(ptr: *const Decoder) -> PbookBytes {
    guarded(
        || {
            let d = unsafe { ptr.as_ref() }.context("缺少解码器")?;
            Ok(PbookBytes::take(serde_json::to_vec(&d.detail())?))
        },
        PbookBytes::empty(),
    )
}
#[no_mangle]
pub unsafe extern "C" fn pbook_frame(
    ptr: *const Decoder,
    frame: u32,
    tall: i32,
    short: i32,
    cc: i32,
) -> PbookBytes {
    guarded(
        || {
            let d = unsafe { ptr.as_ref() }.context("缺少解码器")?;
            ensure!(
                u64::from(frame) < d.manifest["frames"].as_u64().context("帧数")?,
                "帧号越界"
            );
            Ok(PbookBytes::take(d.frame(
                frame as usize,
                tall != 0,
                short,
                cc != 0,
            )?))
        },
        PbookBytes::empty(),
    )
}
#[no_mangle]
pub unsafe extern "C" fn pbook_audio(ptr: *const Decoder, tall: i32) -> PbookBytes {
    guarded(
        || {
            let d = unsafe { ptr.as_ref() }.context("缺少解码器")?;
            Ok(PbookBytes::take(d.wav(tall != 0)?))
        },
        PbookBytes::empty(),
    )
}
#[no_mangle]
pub unsafe extern "C" fn pbook_close(ptr: *mut Decoder) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr) })
    }
}
#[no_mangle]
pub unsafe extern "C" fn pbook_free(bytes: PbookBytes) {
    if !bytes.ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(bytes.ptr, bytes.len)) })
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub unsafe extern "C" fn pbook_tv_verify(path: *const c_char) -> PbookBytes {
    guarded(|| {
        ensure!(!path.is_null(), "缺少书包路径");
        let file = unsafe { CStr::from_ptr(path) }.to_str()?;
        let mut manifest = archive::verify(Path::new(file), None)?;
        manifest.as_object_mut().context("无效书包")?.remove("files");
        Ok(PbookBytes::take(serde_json::to_vec(&manifest)?))
    }, PbookBytes::empty())
}

// Android has no writable global temp directory. The cache path comes from
// Context.getCacheDir(), and the decoder owns the extraction until close.
#[cfg(target_os = "android")]
#[no_mangle]
pub unsafe extern "C" fn pbook_tv_open(
    path: *const c_char,
    cache: *const c_char,
) -> *mut Decoder {
    guarded(|| {
        ensure!(!path.is_null() && !cache.is_null(), "缺少书包路径");
        let file = unsafe { CStr::from_ptr(path) }.to_str()?;
        let cache = unsafe { CStr::from_ptr(cache) }.to_str()?;
        let dir = tempfile::tempdir_in(cache)?;
        Ok(Box::into_raw(Box::new(Decoder::open_in(Path::new(file), dir)?)))
    }, ptr::null_mut())
}

// JNI locks an ARGB_8888 Android bitmap during the copy. Immutable reads
// can overlap, but close only runs after every reader has drained.
#[cfg(target_os = "android")]
#[no_mangle]
pub unsafe extern "C" fn pbook_tv_render(
    ptr: *const Decoder, index: u32, cc: i32, width: u32, height: u32,
    stride: u32, pixels: *mut u8,
) -> i32 {
    use skia_safe::{AlphaType, ColorType, ImageInfo};
    guarded(|| {
        let d = unsafe { ptr.as_ref() }.context("缺少解码器")?;
        ensure!(u64::from(index) < d.manifest["frames"].as_u64().context("帧数")?, "帧号越界");
        ensure!(!pixels.is_null() && (90..=1080).contains(&height)
            && width == height * 16 / 9 && (width * 4..=16384).contains(&stride), "无效的像素缓冲");
        let mut surface = d.engine.paint(index as usize, false, height as i32, cc != 0)?;
        let info = ImageInfo::new((width as i32, height as i32), ColorType::RGBA8888, AlphaType::Premul, None);
        let dst = unsafe { std::slice::from_raw_parts_mut(pixels, (stride * height) as usize) };
        ensure!(surface.read_pixels(&info, dst, stride as usize, (0, 0)), "无法读取帧");
        Ok(1)
    }, 0)
}
