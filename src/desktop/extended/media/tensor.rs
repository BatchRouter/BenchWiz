use super::super::Meter;
use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::ptr::{from_mut, null_mut};
use std::time::{Duration, Instant};

type Handle = *mut c_void;
type DevicePtr = u64;
type ResultCode = c_int;

const THREADS: u32 = 256;
const ROUNDS: u32 = 4096;
const TILES: u32 = 4;
const LANES_PER_WARP: u32 = 32;
const PER_THREAD: usize = 16;
const SECONDS: f64 = 4.5;

fn check(code: ResultCode, call: &str) -> Result<(), String> {
    if code == 0 {
        return Ok(());
    }
    let reason = match code {
        2 => "insufficient GPU memory",
        35 => "update the NVIDIA driver",
        100 => "no CUDA device found",
        209 | 218 | 222 => "driver cannot compile the Tensor Core program",
        _ => "CUDA driver error",
    };
    Err(format!("{call}: {reason} ({code})"))
}

// A private context owns the module and all allocations, even on an early
// return or cancellation. Destroying it restores the caller's context.
struct Context {
    handle: Handle,
    destroy: unsafe extern "system" fn(Handle) -> ResultCode,
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: cuCtxCreate_v2 created this context on this worker thread,
        // and the library containing the destroy function outlives the guard.
        unsafe { (self.destroy)(self.handle) };
    }
}

pub(super) fn measure(ctx: &Meter) -> Result<(f64, String), String> {
    // SAFETY: Load only the system CUDA driver. Every symbol uses its CUDA
    // Driver API signature for Windows x64, with a matching version suffix.
    // The library stays loaded until after the private context is destroyed.
    let cuda = unsafe { Library::load_with_flags("nvcuda.dll", LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(|_| "Requires an NVIDIA GPU and the Windows CUDA driver.")?;
    macro_rules! function {
        ($name:ident ($($param:ty),* $(,)?)) => {
            *cuda.get::<unsafe extern "system" fn($($param),*) -> ResultCode>(
                concat!(stringify!($name), "\0").as_bytes(),
            ).map_err(|_| concat!("Missing CUDA driver entry point ", stringify!($name)))?
        };
    }

    // SAFETY: all output pointers below point to live objects of the
    // documented size. The PTX emits exactly PER_THREAD floats per thread.
    // Each launch synchronizes before host readback or context cleanup.
    unsafe {
        let init = function!(cuInit(c_uint));
        let count = function!(cuDeviceGetCount(*mut c_int));
        let device = function!(cuDeviceGet(*mut c_int, c_int));
        let attribute = function!(cuDeviceGetAttribute(*mut c_int, c_int, c_int));
        let name = function!(cuDeviceGetName(*mut c_char, c_int, c_int));
        let create = function!(cuCtxCreate_v2(*mut Handle, c_uint, c_int));
        let destroy = function!(cuCtxDestroy_v2(Handle));
        let load = function!(cuModuleLoadData(*mut Handle, *const c_void));
        let get = function!(cuModuleGetFunction(*mut Handle, Handle, *const c_char));
        let alloc = function!(cuMemAlloc_v2(*mut DevicePtr, usize));
        let read = function!(cuMemcpyDtoH_v2(*mut c_void, DevicePtr, usize));
        let launch = function!(
            cuLaunchKernel(
                Handle,
                c_uint,
                c_uint,
                c_uint,
                c_uint,
                c_uint,
                c_uint,
                c_uint,
                Handle,
                *mut Handle,
                *mut Handle,
            )
        );
        let sync = function!(cuCtxSynchronize());

        check(init(0), "CUDA initialization")?;
        let mut devices = 0;
        check(count(&mut devices), "CUDA device count")?;
        let mut chosen = None;
        for ordinal in 0..devices {
            let mut id = 0;
            check(device(&mut id, ordinal), "CUDA device selection")?;
            let mut major = 0;
            check(attribute(&mut major, 75, id), "CUDA compute capability")?;
            if major >= 8 {
                chosen = Some(id);
                break;
            }
        }
        let id = chosen.ok_or("Requires an NVIDIA GPU with compute capability 8.0 or newer.")?;
        let mut model = [0u8; 256];
        check(
            name(model.as_mut_ptr().cast(), model.len() as i32, id),
            "GPU name",
        )?;
        let model = String::from_utf8_lossy(model.split(|&v| v == 0).next().unwrap_or_default());
        let mut sms = 0;
        check(attribute(&mut sms, 16, id), "CUDA multiprocessor count")?;
        if !(1..=1024).contains(&sms) {
            return Err("Invalid CUDA multiprocessor count.".into());
        }
        let mut handle = null_mut();
        check(create(&mut handle, 0, id), "Create CUDA context")?;
        let _context = Context { handle, destroy };
        let source = CString::new(include_str!("tensor.ptx")).map_err(|e| e.to_string())?;
        let mut module = null_mut();
        check(
            load(&mut module, source.as_ptr().cast()),
            "Load Tensor Core kernel",
        )?;
        let mut kernel = null_mut();
        check(
            get(&mut kernel, module, c"multiply".as_ptr()),
            "Find matrix kernel",
        )?;

        let blocks = sms as u32 * 8;
        let threads = blocks * THREADS;
        let mut output = vec![0f32; threads as usize * PER_THREAD];
        let bytes = size_of_val(output.as_slice());
        let mut buffer: DevicePtr = 0;
        check(alloc(&mut buffer, bytes), "Allocate matrix results")?;
        let mut rounds = ROUNDS;
        // Two packed FP16 values per register: a = (1, 1/4), b = (1/2, 1/8).
        let mut inputs = [0x3c00_3c00u32, 0x3400_3400, 0x3800_3800, 0x3000_3000];
        let [a0, a1, b0, b1] = inputs.each_mut().map(|x| from_mut(x).cast::<c_void>());
        let mut args = [
            from_mut(&mut buffer).cast(),
            from_mut(&mut rounds).cast(),
            a0,
            a1,
            b0,
            b1,
        ];
        let mut run = || {
            if ctx.cancelled() {
                return Err("Cancelled".to_owned());
            }
            check(
                launch(
                    kernel,
                    blocks,
                    1,
                    1,
                    THREADS,
                    1,
                    1,
                    0,
                    null_mut(),
                    args.as_mut_ptr(),
                    null_mut(),
                ),
                "Launch matrix kernel",
            )?;
            check(sync(), "Complete matrix kernel")
        };
        let mut validate = || {
            check(
                read(output.as_mut_ptr().cast(), buffer, bytes),
                "Read back matrix products",
            )?;
            let scale = (ROUNDS * 16) as f32;
            for (i, &v) in output.iter().enumerate() {
                let expected = scale * [0.5, 0.125, 0.125, 0.03125][i % PER_THREAD / 4];
                if v != expected {
                    return Err("Tensor Core output failed validation.".to_owned());
                }
            }
            Ok(())
        };

        // One instruction per warp per tile performs 16*8*16 multiply-adds.
        // Count a multiply and an add as two operations. Exclude JIT, context
        // setup, warmup and validation. Include launch and synchronization.
        let flops =
            f64::from(threads / LANES_PER_WARP) * f64::from(ROUNDS * TILES) * 16. * 8. * 16. * 2.;
        run()?;
        validate()?;
        let start = Instant::now();
        let mut last = Duration::ZERO;
        let mut launches = 0u64;
        let rate = loop {
            run()?;
            launches += 1;
            let elapsed = start.elapsed();
            if elapsed - last >= Duration::from_millis(100) || elapsed.as_secs_f64() >= SECONDS {
                let throughput = flops * launches as f64 / elapsed.as_secs_f64() / 1e12;
                if elapsed.as_secs_f64() >= SECONDS {
                    break throughput;
                }
                ctx.update((elapsed.as_secs_f64() / SECONDS) as f32, throughput);
                last = elapsed;
            }
        };
        validate()?;
        ctx.update(1.0, rate);
        Ok((
            rate,
            format!("{model} · CUDA Tensor Cores · FP16 in, FP32 accumulation"),
        ))
    }
}
