use crate::host::read_input;
use advhd_archive::WillV2Archive;
use advhd_script::Footer8Envelope;
use advhd_vm::{NativeControlVm, NativeProgram, NativeScriptVm, RunStop};
use std::{
    error::Error,
    ffi::OsString,
    io::{self, Write},
    path::Path,
};

fn input_error(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

pub fn command(args: Vec<OsString>, output: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    if args.len() != 5 {
        return Err(input_error(
            "trace-archive-script requires archive, entry-index, flag-count, number-count, steps",
        )
        .into());
    }
    let mut numbers = Vec::new();
    for arg in &args[1..] {
        numbers.push(
            arg.to_str()
                .ok_or_else(|| input_error("counts must be decimal UTF-8 integers"))?
                .parse::<usize>()?,
        );
    }
    let [entry_index, flags, count, steps]: [usize; 4] = numbers.try_into().unwrap();
    if flags > 1_000_000 || count > 1_000_000 || steps > 10_000 {
        return Err(input_error("trace limits: 1000000 variables per kind, 10000 steps").into());
    }
    let path = Path::new(&args[0]);
    let bytes = read_input(path)?;
    let archive = WillV2Archive::parse(&bytes)?;
    let entry = archive
        .entries()
        .get(entry_index)
        .ok_or_else(|| input_error("archive entry index out of bounds"))?;
    let envelope = Footer8Envelope::split_raw(entry.raw_payload())?;
    let body: Vec<_> = envelope
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    let origin = format!("{}#{}:{}", path.display(), entry_index, entry.name());
    let program = NativeProgram::decode(&body, 1_000_000)?.with_origin(origin);
    let control = NativeControlVm::with_numbers(&program, vec![false; flags], vec![0.0; count], 0)?;
    let mut vm = NativeScriptVm::new(control, 64);
    // At most 10000 records: the CLI owns this bounded buffer, not the VM.
    let mut records = Vec::new();
    let outcome = vm.run(steps, |_| None, |record| records.push(record));
    writeln!(
        output,
        "DIAGNOSTIC zero_initialized=true automatic_resource_routing=false body_bytes={}",
        body.len()
    )?;
    for record in records {
        writeln!(output, "{record:?}")?;
    }
    writeln!(output, "STOP {outcome:?} location={:?}", vm.location())?;
    for frame in vm.call_stack() {
        writeln!(output, "FRAME {frame:?}")?;
    }
    output.flush()?;
    if let RunStop::Blocked(error) = outcome.stop {
        return Err(error.into());
    }
    Ok(())
}
