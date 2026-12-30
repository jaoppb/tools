//! A compiled CEL expression and the load-time checks over it.

use std::collections::BTreeSet;

use cel::Program;
use cel::common::ast::{EntryExpr, Expr as Node, IdedExpr};

use crate::workflow::error::LoadError;
use crate::workflow::schema::HELPERS;

/// A CEL expression with the source it was compiled from.
#[derive(Debug)]
pub struct Expr {
    source: String,
    program: Program,
    reads: BTreeSet<String>,
    fields: BTreeSet<String>,
    token_keys: BTreeSet<String>,
}

impl Expr {
    /// Compiles `source`, then checks every identifier and function it uses
    /// against `known` (schema roots and fact names) and the fixed helpers.
    ///
    /// # Errors
    ///
    /// [`LoadError::Compile`] with the compiler's position, or
    /// [`LoadError::Unknown`] for a name the schema does not define.
    pub fn compile(
        origin: &str,
        source: &str,
        known: &BTreeSet<String>,
    ) -> Result<Self, LoadError> {
        Self::compile_inner(origin, source, known, false)
    }

    /// Compiles a design-token constraint expression, requiring every use of
    /// `tokens` to be a string-literal index (`tokens["key"]`).
    ///
    /// # Errors
    ///
    /// [`LoadError::Compile`] on syntax errors or non-literal `tokens` access,
    /// or [`LoadError::Unknown`] for an unknown identifier or function.
    pub fn compile_constraint(origin: &str, source: &str) -> Result<Self, LoadError> {
        let known = BTreeSet::from(["tokens".to_owned()]);
        Self::compile_inner(origin, source, &known, true)
    }

    fn compile_inner(
        origin: &str,
        source: &str,
        known: &BTreeSet<String>,
        strict_tokens: bool,
    ) -> Result<Self, LoadError> {
        let program = Program::compile(source).map_err(|errors| compile_error(origin, &errors))?;
        let mut walk = Walk::default();
        walk.visit(program.expression(), &mut Vec::new());
        let Walk {
            reads,
            functions,
            fields,
            token_keys,
            invalid_tokens,
            bare_repo,
        } = walk;
        if let Some(name) = reads.iter().find(|name| !known.contains(*name)) {
            return Err(unknown(origin, "identifier", name));
        }
        if strict_tokens && invalid_tokens {
            return Err(LoadError::Compile {
                origin: origin.to_owned(),
                message: "`tokens` must be indexed with a string literal (e.g. `tokens[\"key\"]`)"
                    .to_owned(),
            });
        }
        let unknown_function = functions
            .iter()
            .find(|name| !is_builtin(name) && !HELPERS.contains(&name.as_str()));
        if let Some(name) = unknown_function {
            return Err(unknown(origin, "function", name));
        }
        let program = if bare_repo.is_empty() {
            program
        } else {
            let rewritten = name_bare_repo(source, &program, &bare_repo);
            Program::compile(&rewritten).map_err(|errors| compile_error(origin, &errors))?
        };
        Ok(Self {
            source: source.to_owned(),
            program,
            reads,
            fields,
            token_keys,
        })
    }

    /// The source text.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The compiled program.
    #[must_use]
    pub const fn program(&self) -> &Program {
        &self.program
    }

    /// The free identifiers the expression reads.
    #[must_use]
    pub(crate) const fn reads(&self) -> &BTreeSet<String> {
        &self.reads
    }

    /// The Project fields the expression reads as `issue.fields.<Name>` (also inside `has()`).
    #[must_use]
    pub(crate) const fn fields(&self) -> &BTreeSet<String> {
        &self.fields
    }

    /// The token keys the expression reads as `tokens["<key>"]`.
    #[must_use]
    pub(crate) const fn token_keys(&self) -> &BTreeSet<String> {
        &self.token_keys
    }
}

/// `source` with `.name` after every bare `repo` (`repo` stays a shorthand for
/// `repo.name`, the root being an object). `bare` holds the node ids of those
/// identifiers; the program tells where each was written (`stop` is the last
/// character, inclusive).
fn name_bare_repo(source: &str, program: &Program, bare: &[u64]) -> String {
    let mut ends: Vec<usize> = bare
        .iter()
        .filter_map(|id| program.source_info().offset_for(*id))
        .map(|(_, stop)| stop as usize + 1)
        .collect();
    ends.sort_unstable_by(|first, second| second.cmp(first));
    let mut text: Vec<char> = source.chars().collect();
    for end in ends {
        let end = end.min(text.len());
        text.splice(end..end, ".name".chars());
    }
    text.into_iter().collect()
}

fn unknown(origin: &str, kind: &'static str, name: &str) -> LoadError {
    LoadError::Unknown {
        origin: origin.to_owned(),
        kind,
        name: name.to_owned(),
    }
}

fn compile_error(origin: &str, errors: &impl std::fmt::Display) -> LoadError {
    LoadError::Compile {
        origin: origin.to_owned(),
        message: errors.to_string(),
    }
}

/// Operators (`_&&_`, `!_`, `@in`) are calls in the AST; so are the functions
/// `cel-interpreter` ships and the schema allows. Comprehension macros
/// (`exists`, `all`, `filter`, `map`, `exists_one`) and `has()` are expanded by
/// the parser and never show up as calls.
fn is_builtin(name: &str) -> bool {
    const BUILTINS: &[&str] = &[
        // Operators, as the parser names their calls.
        "_?_:_",
        "_&&_",
        "_||_",
        "!_",
        "-_",
        "_-_",
        "_+_",
        "_*_",
        "_/_",
        "_%_",
        "_==_",
        "_!=_",
        "_>=_",
        "_<=_",
        "_>_",
        "_<_",
        "_[_]",
        "@in",
        "@not_strictly_false",
        // Functions of the interpreter.
        "size",
        "startsWith",
        "endsWith",
        "contains",
        "matches",
        "int",
        "uint",
        "double",
        "string",
        "max",
        "min",
    ];
    BUILTINS.contains(&name)
}

/// What an expression uses: the free identifiers, the functions it calls and the
/// `issue.fields.<Name>` selections.
///
/// The walk follows scopes: a comprehension binds its iteration variables
/// (and the macro accumulator) for its loop and result expressions only, so a
/// name bound in one place does not hide a free identifier spelled the same
/// somewhere else.
#[derive(Default)]
struct Walk {
    reads: BTreeSet<String>,
    functions: BTreeSet<String>,
    fields: BTreeSet<String>,
    token_keys: BTreeSet<String>,
    invalid_tokens: bool,
    /// The ids of the `repo` identifiers that are not the operand of a selection.
    bare_repo: Vec<u64>,
}

impl Walk {
    fn visit(&mut self, node: &IdedExpr, scope: &mut Vec<String>) {
        match &node.expr {
            Node::Unspecified | Node::Literal(_) => {}
            Node::Ident(name) => {
                if !scope.contains(name) {
                    self.reads.insert(name.clone());
                    if name == "repo" {
                        self.bare_repo.push(node.id);
                    }
                    if name == "tokens" {
                        self.invalid_tokens = true;
                    }
                }
            }
            Node::Select(select) => {
                if is_issue_fields(&select.operand, scope) {
                    self.fields.insert(select.field.clone());
                }
                match &select.operand.expr {
                    Node::Ident(name) if name == "repo" && !scope.contains(name) => {
                        self.reads.insert(name.clone());
                    }
                    _ => self.visit(&select.operand, scope),
                }
            }
            Node::Call(call) => {
                self.functions.insert(call.func_name.clone());
                if call.func_name == "_[_]"
                    && call.target.is_none()
                    && call.args.len() == 2
                    && matches!(&call.args[0].expr, Node::Ident(name) if name == "tokens" && !scope.contains(name))
                {
                    self.reads.insert("tokens".to_owned());
                    if let Node::Literal(cel::common::ast::LiteralValue::String(key)) =
                        &call.args[1].expr
                    {
                        self.token_keys.insert(key.to_string());
                    } else {
                        self.invalid_tokens = true;
                        self.visit(&call.args[1], scope);
                    }
                    return;
                }
                if let Some(target) = &call.target {
                    self.visit(target, scope);
                }
                for argument in &call.args {
                    self.visit(argument, scope);
                }
            }
            Node::List(list) => {
                for element in &list.elements {
                    self.visit(element, scope);
                }
            }
            Node::Map(map) => {
                for entry in &map.entries {
                    self.entry(&entry.expr, scope);
                }
            }
            Node::Struct(literal) => {
                for entry in &literal.entries {
                    self.entry(&entry.expr, scope);
                }
            }
            Node::Comprehension(comprehension) => {
                self.visit(&comprehension.iter_range, scope);
                self.visit(&comprehension.accu_init, scope);
                let depth = scope.len();
                scope.push(comprehension.iter_var.clone());
                scope.extend(comprehension.iter_var2.clone());
                scope.push(comprehension.accu_var.clone());
                self.visit(&comprehension.loop_cond, scope);
                self.visit(&comprehension.loop_step, scope);
                self.visit(&comprehension.result, scope);
                scope.truncate(depth);
            }
        }
    }

    fn entry(&mut self, entry: &EntryExpr, scope: &mut Vec<String>) {
        match entry {
            EntryExpr::StructField(field) => self.visit(&field.value, scope),
            EntryExpr::MapEntry(pair) => {
                self.visit(&pair.key, scope);
                self.visit(&pair.value, scope);
            }
        }
    }
}

/// Whether `node` is `issue.fields`, with `issue` the free schema root (not a bound variable).
fn is_issue_fields(node: &IdedExpr, scope: &[String]) -> bool {
    match &node.expr {
        Node::Select(select) if select.field == "fields" => matches!(
            &select.operand.expr,
            Node::Ident(root) if root == "issue" && !scope.iter().any(|bound| bound == "issue")
        ),
        _ => false,
    }
}
