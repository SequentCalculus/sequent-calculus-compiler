//! This module contains the compiler logic for generating mcode files, the abstract machine
//! language machine-code.

use std::{fs::File, io::Write, path::PathBuf, time::Instant};

use printer::Print;

use crate::{Driver, paths::Paths, result::DriverError};

impl Driver {
    /// This function translates a source file to mcode, prints it to a file in the target
    /// directory, and returns the path of that file.
    /// - `path` is the path to the source file.
    pub fn print_mcode(&mut self, path: &PathBuf) -> Result<PathBuf, DriverError> {
        let linearized = self.linearized(path)?;
        let start = Instant::now();
        let code = axcut2mcode::translate_program(&linearized);
        let code_str = code.print_to_string(None);
        self.record_stage("codegen", start.elapsed());

        Paths::create_mcode_dir();

        let mut filename = PathBuf::from(path.file_name().unwrap());
        filename.set_extension("mcode");
        let filename = Paths::mcode_dir().join(filename);

        let mut file = File::create(&filename).expect("Could not create file");
        file.write_all(code_str.as_bytes())
            .expect("Could not write to file");
        Ok(filename)
    }
}
