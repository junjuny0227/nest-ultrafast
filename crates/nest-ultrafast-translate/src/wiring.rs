//! Dependency injection wiring: the IR's modules and classes as the runtime's
//! [`di::Graph`], so that the build and the binary resolve them with the same code, and
//! Nest's startup errors as build diagnostics.

use nest_ultrafast_runtime::di::{
    self, ClassDef, Dep, Entry, Export, Graph, List, ModuleDef, ProviderDef, Token as DiToken,
    WiringError,
};

use crate::ir::{self, Enhancer, ModuleEntry, Program, Source, Token};

/// The diagnostic code of wiring that Nest rejects at startup (docs/diagnostics.md).
pub const WIRING_CODE: &str = "NU0009";

/// A located build error, rendered by the CLI like the frontend's diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub help: Option<String>,
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// A provider or controller of the IR.
#[derive(Clone, Copy)]
pub enum Class<'a> {
    Provider(&'a ir::Provider),
    Controller(&'a ir::Controller),
}

impl<'a> Class<'a> {
    pub fn id(&self) -> &'a str {
        match self {
            Class::Provider(p) => &p.id,
            Class::Controller(c) => &c.id,
        }
    }

    pub fn name(&self) -> &'a str {
        match self {
            Class::Provider(p) => &p.name,
            Class::Controller(c) => &c.name,
        }
    }

    pub fn source(&self) -> &'a Source {
        match self {
            Class::Provider(p) => &p.source,
            Class::Controller(c) => &c.source,
        }
    }

    pub fn deps(&self) -> &'a [ir::Dep] {
        match self {
            Class::Provider(p) => &p.deps,
            Class::Controller(c) => &c.deps,
        }
    }

    pub fn fields(&self) -> &'a [ir::Field] {
        match self {
            Class::Provider(p) => &p.fields,
            Class::Controller(c) => &c.fields,
        }
    }

    pub fn methods(&self) -> &'a [ir::Method] {
        match self {
            Class::Provider(p) => &p.methods,
            Class::Controller(c) => &c.methods,
        }
    }
}

/// The program's classes (providers, then controllers) and its [`Graph`]: class `i` of
/// the graph is `classes[i]`, module `i` is `program.modules[i]`.
pub struct Wiring<'a> {
    pub program: &'a Program,
    pub classes: Vec<Class<'a>>,
    pub graph: Graph,
}

impl<'a> Wiring<'a> {
    pub fn new(program: &'a Program) -> Result<Self, String> {
        let classes: Vec<Class<'a>> = program
            .providers
            .iter()
            .map(Class::Provider)
            .chain(program.controllers.iter().map(Class::Controller))
            .collect();
        let class_index = |id: &str| classes.iter().position(|c| c.id() == id);
        let module_index = |id: &str| program.modules.iter().position(|m| m.id == id);
        let unknown = |id: &str| format!("the IR refers to an unknown class `{id}`");

        let mut graph = Graph {
            classes: classes
                .iter()
                .map(|c| ClassDef::new(c.name(), vec![]))
                .collect(),
            modules: Vec::new(),
            symbols: Vec::new(),
        };
        // A class that the program names but that no module lists (a dependency that
        // nobody provides, an export that nobody declares) gets a class of its own.
        // No module provides it, so the container reports it by name, as Nest does.
        let mut extra: Vec<String> = Vec::new();
        let mut class_or_placeholder = |graph: &mut Graph, id: &str, name: &str| {
            class_index(id).unwrap_or_else(|| {
                let at = extra.iter().position(|e| e == id).unwrap_or_else(|| {
                    graph.classes.push(ClassDef::new(name, vec![]));
                    extra.push(id.to_owned());
                    extra.len() - 1
                });
                classes.len() + at
            })
        };
        for (index, class) in classes.iter().enumerate() {
            let mut deps = Vec::new();
            for dep in class.deps() {
                deps.push(Dep::new(match &dep.token {
                    Token::Class { id, name } => {
                        DiToken::Class(class_or_placeholder(&mut graph, id, name))
                    }
                    Token::Undefined => DiToken::Undefined,
                    Token::Global { name } => DiToken::Global(name.clone()),
                    Token::Builtin { name } => DiToken::Builtin(name.clone()),
                }));
            }
            graph.classes[index].deps = deps;
        }
        for module in &program.modules {
            let entries = |list: &[ModuleEntry], find: &dyn Fn(&str) -> Option<usize>| {
                list.iter()
                    .map(|entry| match &entry.class {
                        None => Ok(Entry::Undefined),
                        Some(id) => find(id).map(Entry::Defined).ok_or_else(|| unknown(id)),
                    })
                    .collect::<Result<Vec<_>, String>>()
            };
            let mut exports = Vec::new();
            for entry in &module.exports {
                exports.push(match &entry.class {
                    None => Entry::Undefined,
                    Some(id) => Entry::Defined(match module_index(id) {
                        Some(m) => Export::Module(m),
                        None => Export::Token(DiToken::Class(class_or_placeholder(
                            &mut graph,
                            id,
                            &entry.name,
                        ))),
                    }),
                });
            }
            let find = |id: &str| class_index(id).ok_or_else(|| unknown(id));
            let mut enhancers = Vec::new();
            for enhancer in &module.enhancers {
                if let Enhancer::Class { class } = &enhancer.enhancer {
                    enhancers.push(find(class)?);
                }
            }
            let mut injectables: Vec<usize> = Vec::new();
            for id in injectable_classes(program, module) {
                let class = find(id)?;
                if !injectables.contains(&class) {
                    injectables.push(class);
                }
            }
            let def = ModuleDef::new(&module.name)
                .imports(entries(&module.imports, &module_index)?)
                .providers(
                    entries(&module.providers, &class_index)?
                        .into_iter()
                        .map(|entry| match entry {
                            Entry::Defined(class) => Entry::Defined(ProviderDef::class(class)),
                            Entry::Undefined => Entry::Undefined,
                        })
                        .collect(),
                )
                .controllers(entries(&module.controllers, &class_index)?)
                .exports(exports)
                .injectables(injectables)
                .enhancers(enhancers);
            graph.modules.push(def);
        }
        Ok(Wiring {
            program,
            classes,
            graph,
        })
    }

    /// Where an error points: the import, entry, export or constructor parameter.
    fn location(&self, error: &WiringError) -> &'a Source {
        let modules = &self.program.modules;
        match error {
            WiringError::UndefinedModule { module, index, .. } => {
                &modules[*module].imports[*index].source
            }
            WiringError::UndefinedEntry {
                module,
                list,
                index,
            } => {
                let list = match list {
                    List::Providers => &modules[*module].providers,
                    List::Controllers => &modules[*module].controllers,
                    List::Exports => &modules[*module].exports,
                };
                &list[*index].source
            }
            WiringError::UnknownExport { module, index } => {
                &modules[*module].exports[*index].source
            }
            WiringError::UnknownDependency { site, .. }
            | WiringError::UndefinedDependency { site, .. } => match site {
                di::Site::Class { class, dep } => &self.classes[*class].deps()[*dep].source,
                di::Site::Provider { module, entry, .. } => {
                    &modules[*module].providers[*entry].source
                }
            },
            WiringError::Circular { token } => match token {
                DiToken::Class(class) if *class < self.classes.len() => {
                    self.classes[*class].source()
                }
                _ => &modules[0].source,
            },
        }
    }

    /// Nest's startup errors for this wiring, as located diagnostics: the first
    /// paragraph of Nest's message is the message, the rest the help.
    pub fn diagnostics(&self, errors: &[WiringError]) -> Vec<Diagnostic> {
        errors
            .iter()
            .map(|error| {
                let text = error.message(&self.graph);
                let text = text.trim_end();
                let (message, help) = match text.split_once("\n\n") {
                    Some((message, help)) => (message.to_owned(), Some(help.to_owned())),
                    None => (text.to_owned(), None),
                };
                let source = self.location(error);
                Diagnostic {
                    code: WIRING_CODE,
                    message,
                    help,
                    file: source.file.clone(),
                    line: source.line,
                    column: source.column,
                }
            })
            .collect()
    }

    /// Resolves the graph: the plan, or the diagnostics for what Nest would reject.
    pub fn plan(&self) -> Result<di::Plan, Vec<Diagnostic>> {
        self.graph
            .plan()
            .map_err(|errors| self.diagnostics(&errors))
    }
}

/// The classes Nest instantiates as injectables of `module`: the guards, interceptors
/// and pipes that its controllers name by class, as `DependenciesScanner`
/// collects them (per controller: guards, interceptors, pipes, each of the class and
/// then of its methods; then the parameters' pipes). Duplicates are left to the caller.
pub fn injectable_classes<'a>(program: &'a Program, module: &'a ir::Module) -> Vec<&'a str> {
    let mut ids = Vec::new();
    let mut push = |list: &'a [Enhancer]| {
        for enhancer in list {
            if let Enhancer::Class { class } = enhancer {
                ids.push(class.as_str());
            }
        }
    };
    for entry in &module.controllers {
        let Some(controller) = entry
            .class
            .as_ref()
            .and_then(|id| program.controllers.iter().find(|c| &c.id == id))
        else {
            continue;
        };
        push(&controller.guards);
        controller.routes.iter().for_each(|r| push(&r.guards));
        push(&controller.interceptors);
        controller.routes.iter().for_each(|r| push(&r.interceptors));
        push(&controller.pipes);
        controller.routes.iter().for_each(|r| push(&r.pipes));
        for route in &controller.routes {
            for param in &route.params {
                push(&param.pipes);
            }
        }
    }
    ids
}

/// The wiring diagnostics of a program; empty when Nest would start it.
pub fn check(program: &Program) -> Result<Vec<Diagnostic>, String> {
    let wiring = Wiring::new(program)?;
    Ok(wiring.plan().err().unwrap_or_default())
}
