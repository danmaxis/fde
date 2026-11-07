//! Host-side stdin converter; no filesystem or Tiled parser enters fde-core.
use fde_environment::laboratory::LabWorld;
use std::{
    io::{Read, Write},
    process::ExitCode,
};

fn convert(reader: impl Read, limit: u64) -> Result<LabWorld, String> {
    let probe = limit
        .checked_add(1)
        .filter(|_| limit > 0)
        .ok_or("invalid input limit")?;
    let mut bytes = Vec::new();
    reader
        .take(probe)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if u64::try_from(bytes.len()).map_err(|_| "input size overflow")? > limit {
        return Err("input exceeds the declared byte budget".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "Tiled input must be UTF-8")?;
    LabWorld::from_tiled_json(text).map_err(|error| format!("Tiled conversion rejected: {error:?}"))
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let limit = match args.as_slice() {
        [] => 16 * 1024 * 1024,
        [help] if help == "--help" => {
            println!(
                "Read finite orthogonal Tiled JSON from stdin; write validated laboratory map JSON to stdout.\nUsage: convert_tiled [--max-input-bytes N]\nDefault input budget: 16777216 bytes."
            );
            return Ok(());
        }
        [flag, value] if flag == "--max-input-bytes" => value
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or("input budget must be positive")?,
        _ => return Err("expected --help or --max-input-bytes N".into()),
    };
    let map = convert(std::io::stdin().lock(), limit)?;
    let mut output = std::io::stdout().lock();
    serde_json::to_writer(&mut output, &map).map_err(|error| error.to_string())?;
    output.write_all(b"\n").map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn conversion_reads_only_the_declared_input_budget() {
        let input = include_str!("../../../scenarios/laboratory/tiled-demo.tmj");
        let map = super::convert(input.as_bytes(), 16 * 1024 * 1024).unwrap();
        assert_eq!((map.width, map.height), (2, 2));
        assert!(super::convert(input.as_bytes(), 10).is_err());
        assert!(super::convert(&[0xff_u8][..], 1024).is_err());
    }
}
