use flate2::{write::DeflateEncoder, Compression};
use std::env;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

const MAGIC: &[u8; 8] = b"AVAPACK2";

const ORT_FILES: &[&str] = &[
    "onnxruntime.dll",
    "onnxruntime_providers_shared.dll",
];

const PARAKEET_FILES: &[(&str, bool)] = &[
    ("config.json", true),
    ("vocab.txt", true),
    ("decoder_joint-model.int8.onnx", false),
    ("encoder-model.int8.onnx", false),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let (ort_only, base_exe, out_exe, ort_dir, parakeet_dir) = if args.len() == 5 && args[1] == "--ort-only" {
        (
            true,
            Path::new(&args[2]),
            Path::new(&args[3]),
            Path::new(&args[4]),
            None,
        )
    } else if args.len() == 5 {
        (
            false,
            Path::new(&args[1]),
            Path::new(&args[2]),
            Path::new(&args[3]),
            Some(Path::new(&args[4])),
        )
    } else {
        eprintln!("Usage:\n  pack_overlay <base_setup_exe> <out_exe> <ort_dir> <parakeet_dir>\n  pack_overlay --ort-only <base_setup_exe> <out_exe> <ort_dir>");
        std::process::exit(2);
    };

    if let Some(parent) = out_exe.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(base_exe, out_exe)?;

    let mut out = BufWriter::with_capacity(
        4 * 1024 * 1024,
        fs::OpenOptions::new().read(true).write(true).open(out_exe)?,
    );
    let payload_offset = out.seek(SeekFrom::End(0))?;
    let mut file_count: u32 = 0;

    for fname in ORT_FILES {
        let src = ort_dir.join(fname);
        if !src.is_file() {
            return Err(format!("Missing ONNX Runtime file: {}", src.display()).into());
        }
        write_entry(&mut out, &src, 0, fname, true)?;
        file_count += 1;
    }

    if !ort_only {
        let parakeet_dir = parakeet_dir.expect("parakeet_dir required in full mode");
        for &(fname, compress) in PARAKEET_FILES {
            let src = parakeet_dir.join(fname);
            if !src.is_file() {
                return Err(format!("Missing Parakeet file: {}", src.display()).into());
            }
            // INT8 ONNX tensors are high-entropy already; raw store enables instant sequential install.
            write_entry(
                &mut out,
                &src,
                0,
                &format!("models/parakeet-tdt-0.6b-v3-int8/{fname}"),
                compress,
            )?;
            file_count += 1;
        }
    }

    out.write_all(&file_count.to_le_bytes())?;
    out.write_all(&payload_offset.to_le_bytes())?;
    out.write_all(MAGIC)?;
    out.flush()?;

    let final_len = fs::metadata(out_exe)?.len();
    println!(
        "Packed {file_count} files at offset {payload_offset} -> {} ({:.1} MB)",
        out_exe.display(),
        final_len as f64 / (1024.0 * 1024.0)
    );
    Ok(())
}

fn write_entry<W: Write + Seek>(
    out: &mut W,
    src_path: &Path,
    target_kind: u8,
    rel_path: &str,
    compress: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let uncomp_len = fs::metadata(src_path)?.len();
    if uncomp_len == 0 {
        return Err(format!("Refusing empty source file: {}", src_path.display()).into());
    }
    let rel_bytes = rel_path.as_bytes();
    let mode: u8 = if compress { 1 } else { 0 };

    out.write_all(&[target_kind, mode])?;
    out.write_all(&(rel_bytes.len() as u16).to_le_bytes())?;
    out.write_all(rel_bytes)?;
    out.write_all(&uncomp_len.to_le_bytes())?;

    let comp_len_pos = out.stream_position()?;
    out.write_all(&0u64.to_le_bytes())?;

    let data_start = out.stream_position()?;
    let mut reader = BufReader::with_capacity(2 * 1024 * 1024, File::open(src_path)?);
    if compress {
        let mut enc = DeflateEncoder::new(&mut *out, Compression::fast());
        let copied = io::copy(&mut reader, &mut enc)?;
        if copied != uncomp_len {
            return Err(format!("Short read on {}", src_path.display()).into());
        }
        enc.finish()?;
    } else {
        let copied = io::copy(&mut reader, &mut *out)?;
        if copied != uncomp_len {
            return Err(format!("Short read on {}", src_path.display()).into());
        }
    }
    let data_end = out.stream_position()?;
    let comp_len = data_end - data_start;

    out.seek(SeekFrom::Start(comp_len_pos))?;
    out.write_all(&comp_len.to_le_bytes())?;
    out.seek(SeekFrom::Start(data_end))?;

    println!(
        "  + {rel_path} (kind={target_kind}, mode={mode}, {:.1} MB -> {:.1} MB)",
        uncomp_len as f64 / (1024.0 * 1024.0),
        comp_len as f64 / (1024.0 * 1024.0)
    );
    Ok(())
}
