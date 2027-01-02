//! Better Town Map's engine in Rust. It reads your own Pokémon ROM and answers Better Town Map's API with the same
//! JSON and pictures as the Python backend: for the static site as WebAssembly (no Python to
//! download), and for the server as a native library. Red to Emerald and the DS games; the PNG writer (png.rs)
//! serves every game.
//!
//! Everything goes through the C functions below, the same for WebAssembly and the native library.

pub mod api;
pub mod ds;
pub mod escape;
pub mod gb1;
pub mod gba;
pub mod gbc;
pub mod moves;
pub mod music;
pub mod names;
pub mod png;
pub mod pyrandom;
pub mod reach;
pub mod spawns;
pub mod terrain;
pub mod tiles;

/// Runs a reader; None if it gave up halfway (a damaged game), so one game can't stop the program.
/// WebAssembly can't catch that: there the page's worker starts afresh without the game.
fn careful<T>(run: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).ok()
}

fn hand_out(mut v: Vec<u8>, out_len: *mut usize) -> *mut u8 {
    v.shrink_to_fit();
    // SAFETY: the caller passes a writable usize (see the functions' contracts)
    unsafe { *out_len = v.len() };
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Room for `len` bytes, for the caller to fill.
#[no_mangle]
pub extern "C" fn tiles_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Give back what tiles_alloc, tiles_encode_png or pk_request handed out.
///
/// # Safety
/// `ptr` and `len` must be exactly what one of them returned, given back once.
#[no_mangle]
pub unsafe extern "C" fn tiles_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len));
}

/// A PNG of width × height RGBA pixels; its length goes to `out_len`.
///
/// # Safety
/// `rgba` must point to width × height × 4 readable bytes, `out_len` to a writable usize.
#[no_mangle]
pub unsafe extern "C" fn tiles_encode_png(rgba: *const u8, width: u32, height: u32, out_len: *mut usize) -> *mut u8 {
    let pixels = std::slice::from_raw_parts(rgba, width as usize * height as usize * 4);
    hand_out(png::encode_png(pixels, width, height), out_len)
}

/// A new, empty set of games.
#[no_mangle]
pub extern "C" fn pk_new() -> *mut api::Library {
    Box::into_raw(Box::default())
}

/// Read a game file into the set: 1 if the Rust engine reads it, 0 if not (Python's job).
///
/// # Safety
/// `lib` from pk_new; `name` and `data` readable for their lengths, `name` UTF-8.
#[no_mangle]
pub unsafe extern "C" fn pk_add(lib: *mut api::Library, name: *const u8, name_len: usize, data: *const u8, data_len: usize) -> i32 {
    let name = std::str::from_utf8(std::slice::from_raw_parts(name, name_len)).unwrap_or("game");
    let data = std::slice::from_raw_parts(data, data_len).to_vec();
    careful(|| (*lib).add(name, data)).unwrap_or(false) as i32
}

/// pk_add for bytes the caller put in room from tiles_alloc(data_len): the set takes them over
/// instead of copying them (a DS game is 128 to 256 MB), so the caller doesn't free them.
///
/// # Safety
/// `lib` from pk_new; `name` readable UTF-8; `data` exactly what tiles_alloc(data_len) returned, filled.
#[no_mangle]
pub unsafe extern "C" fn pk_take(lib: *mut api::Library, name: *const u8, name_len: usize, data: *mut u8, data_len: usize) -> i32 {
    let name = std::str::from_utf8(std::slice::from_raw_parts(name, name_len)).unwrap_or("game");
    let data = Vec::from_raw_parts(data, data_len, data_len);
    careful(|| (*lib).add(name, data)).unwrap_or(false) as i32
}

/// The answer to api/{path}: status, kind and body (api::pack); free it with tiles_free.
///
/// # Safety
/// `lib` from pk_new; `path` readable UTF-8 of `path_len` bytes; `out_len` a writable usize.
#[no_mangle]
pub unsafe extern "C" fn pk_request(lib: *mut api::Library, path: *const u8, path_len: usize, out_len: *mut usize) -> *mut u8 {
    let path = std::str::from_utf8(std::slice::from_raw_parts(path, path_len)).unwrap_or("");
    let reply = careful(|| (*lib).answer(path)).unwrap_or(api::Reply::Broken);
    hand_out(api::pack(reply), out_len)
}
