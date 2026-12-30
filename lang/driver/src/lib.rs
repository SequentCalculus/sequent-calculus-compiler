//! This crate contains the driver that manages the various compilation steps of a file and
//! that contains the logic for computing all intermediate representations. The representations can
//! be printed in textual mode or as LaTeX code.

use std::{
    collections::HashMap,
    fmt::Write as _,
    fs::{self, File, remove_dir_all},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

use core2axcut::program::shrink_prog;
use fun::{
    self,
    parser::parse_module,
    syntax::program::{CheckedProgram, Program},
};
use fun2core::program::compile_prog;
use latex::{Arch, LATEX_END, LATEX_PRINT_CFG, latex_all_template, latex_start};
use paths::{Paths, TARGET_PATH};
use printer::{Print, PrintCfg};
use result::DriverError;

pub mod backends;
pub mod latex;
pub mod paths;
pub mod result;

/// This constant defines the font size for LaTeX code.
const FONTSIZE: &str = "scriptsize";

/// This struct defines the driver that manages the various compilation steps of a file and that
/// contains the logic for computing all intermediate representations. It is able to cache
/// intermediate results for better performance.
pub struct Driver {
    /// File sources
    sources: HashMap<PathBuf, String>,
    /// Parsed but not typechecked
    parsed: HashMap<PathBuf, Program>,
    /// Typechecked
    checked: HashMap<PathBuf, CheckedProgram>,
    /// Compiled to core, but not yet focused
    compiled: HashMap<PathBuf, core_lang::syntax::Prog>,
    /// Uniquified in core, but not yet focused,
    uniquified: HashMap<PathBuf, core_lang::syntax::Prog>,
    /// Flattened and type-checked core, before focusing
    flattened: HashMap<PathBuf, core_lang::syntax::Prog>,
    /// Compiled to core and focused
    focused: HashMap<PathBuf, core_lang::syntax::program::FsProg>,
    /// Compiled to non-linearized axcut
    shrunk: HashMap<PathBuf, axcut::syntax::Prog>,
    /// Compiled to linearized axcut
    linearized: HashMap<PathBuf, axcut::syntax::Prog>,
}

/// This enum encodes whether the representations are printed in textual mode or as LaTeX code.
#[derive(Clone, Copy)]
pub enum PrintMode {
    Textual,
    Latex,
}

impl Driver {
    /// This function creates a new driver.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Driver {
            sources: HashMap::new(),
            parsed: HashMap::new(),
            checked: HashMap::new(),
            compiled: HashMap::new(),
            uniquified: HashMap::new(),
            flattened: HashMap::new(),
            focused: HashMap::new(),
            shrunk: HashMap::new(),
            linearized: HashMap::new(),
        }
    }

    /// This function returns the unparsed source code for the given file.
    pub fn source(&mut self, path: &PathBuf) -> Result<String, DriverError> {
        // Check for a cache hit.
        if let Some(res) = self.sources.get(path) {
            return Ok(res.clone());
        }

        let content =
            fs::read_to_string(path.clone()).expect("Should have been able to read the file");
        self.sources.insert(path.clone(), content.clone());
        Ok(content)
    }

    /// This function returns the parsed source code for the given file.
    pub fn parsed(&mut self, path: &PathBuf) -> Result<Program, DriverError> {
        // Check for a cache hit.
        if let Some(res) = self.parsed.get(path) {
            return Ok(res.clone());
        }

        let content = self.source(path)?;
        let parsed = parse_module(&content).map_err(DriverError::ParseError)?;
        self.parsed.insert(path.clone(), parsed.clone());
        Ok(parsed)
    }

    /// This function returns the typechecked source code of the given file.
    pub fn checked(&mut self, path: &PathBuf) -> Result<CheckedProgram, DriverError> {
        // Check for cache hit.
        if let Some(res) = self.checked.get(path) {
            return Ok(res.clone());
        }

        let parsed = self.parsed(path)?;
        let checked = parsed.check().map_err(DriverError::TypeError)?;

        // Emit warnings only when computing a fresh checked program.
        for warning in &checked.warnings {
            let report = self.warning_to_report(warning.clone(), path);
            eprintln!("{report:?}");
        }

        self.checked.insert(path.clone(), checked.clone());
        Ok(checked)
    }

    /// This function returns the [Core](core_lang) code of the given file.
    pub fn compiled(&mut self, path: &PathBuf) -> Result<core_lang::syntax::Prog, DriverError> {
        // Check for cache hit.
        if let Some(res) = self.compiled.get(path) {
            return Ok(res.clone());
        }

        let checked = self.checked(path)?;
        let compiled = compile_prog(checked);
        self.compiled.insert(path.clone(), compiled.clone());
        Ok(compiled)
    }

    /// This function prints the compiled code to a file in the target directory.
    pub fn print_compiled(&mut self, path: &PathBuf, mode: PrintMode) -> Result<(), DriverError> {
        let compiled = self.compiled(path)?;

        Paths::create_compiled_dir();

        let mut filename = PathBuf::from(path.file_name().unwrap());
        match mode {
            PrintMode::Textual => {
                filename.set_extension("txt");
            }
            PrintMode::Latex => {
                filename.set_extension("tex");
            }
        }

        let filename = Paths::compiled_dir().join(filename);
        let mut file = File::create(filename).expect("Could not create file");
        match mode {
            PrintMode::Textual => {
                compiled
                    .print_io(&PrintCfg::default(), &mut file)
                    .expect("Could not write to file");
            }
            PrintMode::Latex => {
                file.write_all(latex_start(FONTSIZE).as_bytes()).unwrap();
                compiled
                    .print_latex(&LATEX_PRINT_CFG, &mut file)
                    .expect("Could not write to file");
                file.write_all(LATEX_END.as_bytes()).unwrap();
            }
        }
        Ok(())
    }

    /// This function returns the uniquified version of the [Core](core_lang) code.
    pub fn uniquified(&mut self, path: &PathBuf) -> Result<core_lang::syntax::Prog, DriverError> {
        if let Some(res) = self.uniquified.get(path) {
            return Ok(res.clone());
        }

        let mut compiled = self.compiled(path)?;
        compiled.uniquify();
        self.uniquified.insert(path.clone(), compiled.clone());
        Ok(compiled)
    }

    pub fn print_uniquified(&mut self, path: &PathBuf, mode: PrintMode) -> Result<(), DriverError> {
        let uniquified = self.uniquified(path)?;
        Paths::create_uniquified_dir();
        let mut filename = PathBuf::from(path.file_name().unwrap());
        match mode {
            PrintMode::Textual => {
                filename.set_extension("txt");
            }
            PrintMode::Latex => {
                filename.set_extension("tex");
            }
        }
        let filename = Paths::uniquified_dir().join(filename);

        let mut file = File::create(filename).expect("Could not create file");
        match mode {
            PrintMode::Textual => {
                uniquified
                    .print_io(&PrintCfg::default(), &mut file)
                    .expect("Could not write to file");
            }
            PrintMode::Latex => {
                file.write_all(latex_start(FONTSIZE).as_bytes()).unwrap();
                uniquified
                    .print_latex(&LATEX_PRINT_CFG, &mut file)
                    .expect("Could not write to file");
                file.write_all(LATEX_END.as_bytes()).unwrap();
            }
        }
        Ok(())
    }

    /// Returns flattened type-checked core, computing and caching it if needed
    pub fn flatten(&mut self, path: &PathBuf) -> Result<core_lang::syntax::Prog, DriverError> {
        if let Some(res) = self.flattened.get(path) {
            return Ok(res.clone());
        }

        let uniquified = self.uniquified(path)?;
        let flattened = core_lang::pattern_flattening::traverse::flatten_program(uniquified)
            .map_err(DriverError::PatternFlatteningError)?;
        core_lang::typing::check_program(&flattened).map_err(DriverError::CoreTypingError)?;

        self.flattened.insert(path.clone(), flattened.clone());

        Ok(flattened)
    }

    /// Writes flattened Core to a file in the target directory
    pub fn print_flattened(&mut self, path: &PathBuf, mode: PrintMode) -> Result<(), DriverError> {
        let flattened = self.flatten(path)?;

        Paths::create_flattened_dir();

        let mut filename = PathBuf::from(path.file_name().unwrap());
        match mode {
            PrintMode::Textual => {
                filename.set_extension("txt");
            }
            PrintMode::Latex => {
                filename.set_extension("tex");
            }
        }

        let filename = Paths::flattened_dir().join(filename);
        let mut file = File::create(filename).expect("Could not create file");
        match mode {
            PrintMode::Textual => {
                flattened
                    .print_io(&PrintCfg::default(), &mut file)
                    .expect("Could not write to file");
            }
            PrintMode::Latex => {
                file.write_all(latex_start(FONTSIZE).as_bytes()).unwrap();
                flattened
                    .print_latex(&LATEX_PRINT_CFG, &mut file)
                    .expect("Could not write to file");
                file.write_all(LATEX_END.as_bytes()).unwrap();
            }
        }
        Ok(())
    }

    /// This function returns the focused version of the [Core](core_lang) code.
    pub fn focused(
        &mut self,
        path: &PathBuf,
    ) -> Result<core_lang::syntax::program::FsProg, DriverError> {
        // Check for cache hit.
        if let Some(res) = self.focused.get(path) {
            return Ok(res.clone());
        }

        let flattened = self.flatten(path)?;
        let focused = flattened.focus();
        self.focused.insert(path.clone(), focused.clone());
        Ok(focused)
    }

    /// This function prints the focused code to a file in the target directory.
    pub fn print_focused(&mut self, path: &PathBuf, mode: PrintMode) -> Result<(), DriverError> {
        let focused = self.focused(path)?;

        Paths::create_focused_dir();

        let mut filename = PathBuf::from(path.file_name().unwrap());
        match mode {
            PrintMode::Textual => {
                filename.set_extension("txt");
            }
            PrintMode::Latex => {
                filename.set_extension("tex");
            }
        }
        let filename = Paths::focused_dir().join(filename);

        let mut file = File::create(filename).expect("Could not create file");
        match mode {
            PrintMode::Textual => {
                focused
                    .print_io(&PrintCfg::default(), &mut file)
                    .expect("Could not write to file");
            }
            PrintMode::Latex => {
                file.write_all(latex_start(FONTSIZE).as_bytes()).unwrap();
                focused
                    .print_latex(&LATEX_PRINT_CFG, &mut file)
                    .expect("Could not write to file");
                file.write_all(LATEX_END.as_bytes()).unwrap();
            }
        }
        Ok(())
    }

    /// This function returns the non-linearized [AxCut](axcut) version of the file.
    pub fn shrunk(&mut self, path: &PathBuf) -> Result<axcut::syntax::Prog, DriverError> {
        // Check for cache hit.
        if let Some(res) = self.shrunk.get(path) {
            return Ok(res.clone());
        }

        let focused = self.focused(path)?;
        let shrunk = shrink_prog(focused);
        self.shrunk.insert(path.clone(), shrunk.clone());
        Ok(shrunk)
    }

    /// This function prints the non-linearized [AxCut](axcut) code to a file in the target directory.
    pub fn print_shrunk(&mut self, path: &PathBuf, mode: PrintMode) -> Result<(), DriverError> {
        let shrunk = self.shrunk(path)?;

        Paths::create_shrunk_dir();

        let mut filename = PathBuf::from(path.file_name().unwrap());
        match mode {
            PrintMode::Textual => {
                filename.set_extension("txt");
            }
            PrintMode::Latex => {
                filename.set_extension("tex");
            }
        }
        let filename = Paths::shrunk_dir().join(filename);

        let mut file = File::create(filename).expect("Could not create file");
        match mode {
            PrintMode::Textual => {
                shrunk
                    .print_io(&PrintCfg::default(), &mut file)
                    .expect("Could not write to file");
            }
            PrintMode::Latex => {
                file.write_all(latex_start(FONTSIZE).as_bytes()).unwrap();
                shrunk
                    .print_latex(&LATEX_PRINT_CFG, &mut file)
                    .expect("Could not write to file");
                file.write_all(LATEX_END.as_bytes()).unwrap();
            }
        }
        Ok(())
    }

    /// This function returns the linearized [AxCut](axcut) version of the file.
    pub fn linearized(&mut self, path: &PathBuf) -> Result<axcut::syntax::Prog, DriverError> {
        // Check for cache hit.
        if let Some(res) = self.linearized.get(path) {
            return Ok(res.clone());
        }

        let mut shrunk = self.shrunk(path)?;
        shrunk.linearize();
        self.linearized.insert(path.clone(), shrunk.clone());
        Ok(shrunk)
    }

    /// This function prints the linearized [AxCut](axcut) code to a file in the target directory.
    pub fn print_linearized(&mut self, path: &PathBuf, mode: PrintMode) -> Result<(), DriverError> {
        let linearized = self.linearized(path)?;

        Paths::create_linearized_dir();

        let mut filename = PathBuf::from(path.file_name().unwrap());
        match mode {
            PrintMode::Textual => {
                filename.set_extension("txt");
            }
            PrintMode::Latex => {
                filename.set_extension("tex");
            }
        }
        let filename = Paths::linearized_dir().join(filename);

        let mut file = File::create(filename).expect("Could not create file");
        match mode {
            PrintMode::Textual => {
                linearized
                    .print_io(&PrintCfg::default(), &mut file)
                    .expect("Could not write to file");
            }
            PrintMode::Latex => {
                file.write_all(latex_start(FONTSIZE).as_bytes()).unwrap();
                linearized
                    .print_latex(&LATEX_PRINT_CFG, &mut file)
                    .expect("Could not write to file");
                file.write_all(LATEX_END.as_bytes()).unwrap();
            }
        }
        Ok(())
    }

    /// This function prints the parsed source code as LaTeX code.
    pub fn print_parsed_tex(
        &mut self,
        path: &PathBuf,
        cfg: &PrintCfg,
        fontsize: &str,
    ) -> Result<(), DriverError> {
        let parsed = self.parsed(path)?;

        Paths::create_pdf_dir();

        let mut filename = PathBuf::from(path.file_name().unwrap());
        filename.set_extension("tex");
        let filename = Paths::pdf_dir().join(filename);

        let mut stream: Box<dyn io::Write> =
            Box::new(fs::File::create(filename).expect("Failed to create file"));

        stream.write_all(latex_start(fontsize).as_bytes()).unwrap();

        parsed
            .print_latex(cfg, &mut stream)
            .expect("Failed to print to stdout");
        println!();

        stream.write_all(LATEX_END.as_bytes()).unwrap();
        Ok(())
    }

    /// This function prints representations as LaTeX code.
    pub fn print_latex_all(&mut self, path: &Path, backend: &Arch) -> Result<(), DriverError> {
        Paths::create_pdf_dir();

        let filename = path.file_stem().unwrap();
        let contents = latex_all_template(filename.to_str().unwrap(), backend);

        let filepath = append_to_path(&Paths::pdf_dir().join(filename), "All.tex");

        let mut file = fs::File::create(filepath.clone()).expect("Failed to create file");
        file.write_all(contents.as_bytes()).unwrap();

        Command::new("pdflatex")
            .current_dir(Paths::pdf_dir())
            .arg(filepath.file_name().unwrap())
            .status()
            .map_err(|_| DriverError::BinaryNotFound {
                bin_name: "pdflatex".to_string(),
            })?;

        Ok(())
    }

    /// This function opens the PDF containing the LaTeX code.
    pub fn open_pdf(&mut self, path: &Path) -> Result<(), DriverError> {
        let filename = path.file_stem().unwrap();
        let filepath = append_to_path(&Paths::pdf_dir().join(filename), "All.pdf");
        let _ = opener::open(filepath);
        Ok(())
    }

    /// This function converts a [`DriverError`] to a [`miette`] report.
    pub fn error_to_report(&mut self, err: DriverError, path: &PathBuf) -> miette::Report {
        let content = self.source(path).expect("Couldn't find source file");
        let err: miette::Error = err.into();
        err.with_source_code(content)
    }

    /// Converts a typechecking warning to a report with the associated source code.
    pub fn warning_to_report(
        &mut self,
        warning: fun::typing::Warning,
        path: &PathBuf,
    ) -> miette::Report {
        let content = self.source(path).expect("Couldn't find source file");
        let report = miette::Report::new(warning);
        report.with_source_code(content)
    }

    /// This function deletes all files in the target directory.
    pub fn clean() {
        remove_dir_all(TARGET_PATH).expect("Could not delete target directory");
    }
}

/// This function appends a string to a path.
fn append_to_path(p: &Path, s: &str) -> PathBuf {
    let mut p_osstr = p.as_os_str().to_owned();
    p_osstr.push(s);
    p_osstr.into()
}

/// This constant contains the template of the C driver.
pub const C_DRIVER_TEMPLATE: &str = include_str!("../infrastructure/driver-template.c");

/// This function generates the correct version of the C driver from the
/// [template](C_DRIVER_TEMPLATE). It is parametrized by the number of arguments of the program and
/// the heap size the program needs.
pub fn generate_c_driver(number_of_arguments: usize, heap_size: Option<usize>) -> PathBuf {
    let mut asm_main_prototype = "asm_main(void *heap".to_string();
    for i in 1..=number_of_arguments {
        write!(&mut asm_main_prototype, ", int64_t input{i}")
            .expect("Could not append to String in generation of C driver");
    }
    asm_main_prototype.push(')');

    let mut asm_main_call = "asm_main(heap".to_string();
    for i in 1..=number_of_arguments {
        write!(&mut asm_main_call, ", atoi(argv[{i}])")
            .expect("Could not append to String in generation of C driver");
    }
    asm_main_call.push(')');

    let c_driver = C_DRIVER_TEMPLATE
        .replace("asm_main(void *heap)", &asm_main_prototype)
        .replace(
            "(argc != 1 + 0)",
            &format!("(argc != 1 + {number_of_arguments})"),
        )
        .replace("asm_main(heap)", &asm_main_call);
    let c_driver = if let Some(heap_size) = heap_size {
        c_driver.replace(
            "heapsize = UINT64_C(1024 * 1024) * 32",
            &format!("heapsize = UINT64_C(1024 * 1024) * {heap_size}"),
        )
    } else {
        c_driver
    };

    Paths::create_infrastructure_dir();
    let filename = if let Some(heap_size) = heap_size {
        format!("driver{number_of_arguments}_{heap_size}.c")
    } else {
        format!("driver{number_of_arguments}.c")
    };
    let filepath = Paths::infrastructure_dir().join(filename);
    if !filepath.exists() {
        let mut file = File::create(&filepath).expect("Could not create C-driver file");
        file.write_all(c_driver.as_bytes())
            .expect("Could not write to C-driver file");
    }

    filepath
}

/// This constant contains the code of the IO runtime.
pub const IO_RUNTIME: &[u8] = include_bytes!("../infrastructure/io.c");

/// This function generates the puts the IO runtime into the correct place.
pub fn generate_io_runtime() -> PathBuf {
    Paths::create_infrastructure_dir();
    let filepath = Paths::infrastructure_dir().join("io.c");
    if !filepath.exists() {
        let mut file = File::create(&filepath).expect("Could not create IO runtime file");
        file.write_all(IO_RUNTIME)
            .expect("Could not write IO runtime file");
    }

    filepath
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, rc::Rc};

    use core_lang::{
        pattern_typing::PatternError,
        syntax::{
            AnyPattern, Arguments, Chirality, Cns, ContextBinding, CtorSig, Cut, Data,
            DataDeclaration, Def, Exit, Identifier, Literal, NestedClause, NestedXCase, Pattern,
            Prd, Prog, Statement, Term, Ty, TypingContext, XVar, Xtor,
        },
        typing::TypingError,
    };

    use super::{Driver, DriverError};

    fn id(name: &str) -> Identifier {
        Identifier::new(name.to_string())
    }

    fn exit(code: i64) -> Statement {
        Statement::Exit(Exit {
            arg: Rc::new(Term::Literal(Literal { lit: code })),
            ty: Ty::I64,
        })
    }

    fn program(body: Statement) -> Prog {
        Prog {
            defs: vec![Def {
                name: id("main"),
                context: TypingContext::default(),
                body,
            }],
            data_types: vec![],
            codata_types: vec![],
            max_id: 0,
        }
    }

    // Matches Succ(Zero) first and uses a wildcard as the fallback.
    fn nested_program() -> Prog {
        let nat = Ty::Decl(id("Nat"));

        let zero_pattern = AnyPattern::Producer(Pattern::Xtor(Xtor {
            prdcns: Prd,
            name: id("Zero"),
            args: vec![],
            ty: nat.clone(),
        }));

        let consumer = Term::NestedXCase(NestedXCase {
            prdcns: Cns,
            clauses: vec![
                NestedClause {
                    pattern: AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id("Succ"),
                        args: vec![zero_pattern],
                        ty: nat.clone(),
                    })),
                    body: Rc::new(exit(0)),
                },
                NestedClause {
                    pattern: AnyPattern::Producer(Pattern::Wildcard {
                        chi: Prd,
                        ty: nat.clone(),
                    }),
                    body: Rc::new(exit(1)),
                },
            ],
            ty: nat.clone(),
        });

        let producer = Term::Xtor(Xtor {
            prdcns: Prd,
            name: id("Zero"),
            args: Arguments::default(),
            ty: nat.clone(),
        });

        let mut result = program(Statement::Cut(Cut::new(producer, consumer, nat.clone())));

        result.data_types.push(DataDeclaration {
            dat: Data,
            name: id("Nat"),
            xtors: vec![
                CtorSig {
                    xtor: Data,
                    name: id("Zero"),
                    args: TypingContext::default(),
                },
                CtorSig {
                    xtor: Data,
                    name: id("Succ"),
                    args: TypingContext {
                        bindings: vec![ContextBinding {
                            var: id("pred"),
                            chi: Chirality::Prd,
                            ty: nat,
                        }],
                    },
                },
            ],
        });

        result
    }

    #[test]
    fn focused_lowers_nested_matches_before_focusing() {
        let path = PathBuf::from("driver-nested.sc");
        let mut driver = Driver::new();
        driver.compiled.insert(path.clone(), nested_program());

        let focused = driver
            .focused(&path)
            .expect("Nested matches must be lowered");

        // The mixed column emits a top-level fallback handler.
        assert_eq!(focused.defs.len(), 2);
        assert!(driver.focused.contains_key(&path));
    }

    #[test]
    fn focused_reports_pattern_compilation_errors() {
        let path = PathBuf::from("driver-missing-declaration.sc");
        let mut source = nested_program();

        // Intentionally invalidate the declaration environment.
        source.data_types.clear();

        let mut driver = Driver::new();
        driver.compiled.insert(path.clone(), source);

        let result = driver.focused(&path);

        assert!(matches!(
            result,
            Err(DriverError::PatternFlatteningError(
                PatternError::ExpectedDataType { found }
            )) if found == Ty::Decl(id("Nat"))
        ));

        // Failed compilation must not populate the focused cache.
        assert!(!driver.focused.contains_key(&path));
    }

    #[test]
    fn focused_reports_flat_core_typing_errors() {
        let path = PathBuf::from("driver-unbound-variable.sc");

        let body = Statement::Exit(Exit {
            arg: Rc::new(Term::XVar(XVar {
                prdcns: Prd,
                var: id("missing"),
                ty: Ty::I64,
            })),
            ty: Ty::I64,
        });

        let mut driver = Driver::new();
        driver.compiled.insert(path.clone(), program(body));

        let result = driver.focused(&path);

        assert!(matches!(
            result,
            Err(DriverError::CoreTypingError(
                TypingError::UnboundBinder { name }
            )) if name == id("missing")
        ));

        // Ill-typed output must not reach the focused cache.
        assert!(!driver.focused.contains_key(&path));
    }

    #[test]
    fn flatten_caches_and_reuses_checked_core() {
        let path = PathBuf::from("driver-flatten-cache.sc");
        let mut driver = Driver::new();
        driver.compiled.insert(path.clone(), nested_program());

        let first = driver.flatten(&path).expect("Flattening must succeed");

        assert_eq!(driver.flattened.get(&path), Some(&first));
        assert!(!driver.focused.contains_key(&path));

        // Recomputing from this prerequisite would fail.
        let mut invalid = nested_program();
        invalid.data_types.clear();
        driver.uniquified.insert(path.clone(), invalid);

        let second = driver
            .flatten(&path)
            .expect("The cached program must bypass the invalid prerequisite");

        assert_eq!(second, first);
        assert_eq!(driver.flattened.get(&path), Some(&first));
        assert!(!driver.focused.contains_key(&path));
    }

    #[test]
    fn flatten_does_not_cache_pattern_errors() {
        let path = PathBuf::from("driver-flatten-pattern-error.sc");
        let mut source = nested_program();
        source.data_types.clear();

        let mut driver = Driver::new();
        driver.compiled.insert(path.clone(), source);

        let result = driver.flatten(&path);

        assert!(matches!(
            result,
            Err(DriverError::PatternFlatteningError(
                PatternError::ExpectedDataType { found }
            )) if found == Ty::Decl(id("Nat"))
        ));
        assert!(!driver.flattened.contains_key(&path));
        assert!(!driver.focused.contains_key(&path));
    }

    #[test]
    fn flatten_does_not_cache_typing_errors() {
        let path = PathBuf::from("driver-flatten-typing-error.sc");
        let body = Statement::Exit(Exit {
            arg: Rc::new(Term::XVar(XVar {
                prdcns: Prd,
                var: id("missing"),
                ty: Ty::I64,
            })),
            ty: Ty::I64,
        });

        let mut driver = Driver::new();
        driver.compiled.insert(path.clone(), program(body));

        let result = driver.flatten(&path);

        assert!(matches!(
            result,
            Err(DriverError::CoreTypingError(
                TypingError::UnboundBinder { name }
            )) if name == id("missing")
        ));
        assert!(!driver.flattened.contains_key(&path));
        assert!(!driver.focused.contains_key(&path));
    }

    #[test]
    fn focused_reuses_the_flattened_cache() {
        let path = PathBuf::from("driver-focused-flatten-cache.sc");
        let cached = program(exit(7));
        let expected = cached.clone().focus();

        let mut driver = Driver::new();
        driver.flattened.insert(path.clone(), cached.clone());

        // Focusing must obtain the cached flat program through Driver::flatten.
        let mut invalid = nested_program();
        invalid.data_types.clear();
        driver.uniquified.insert(path.clone(), invalid);

        let focused = driver
            .focused(&path)
            .expect("Focusing must reuse the cached flat program");

        assert_eq!(focused, expected);
        assert_eq!(driver.focused.get(&path), Some(&focused));
        assert_eq!(driver.flattened.get(&path), Some(&cached));
    }
}
