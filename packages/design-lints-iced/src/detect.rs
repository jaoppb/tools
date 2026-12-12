//! What each rule looks for in an expression, resolved through types: a call counts only when it
//! is an item of an `iced*` crate, so a local `fn button` or `struct Color` never matches.

use std::collections::HashSet;
use std::path::PathBuf;

use rustc_ast::LitKind;
use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::DefId;
use rustc_hir::{Expr, ExprKind, UnOp};
use rustc_lint::{LateContext, LintContext};
use rustc_middle::ty::TyKind;
use rustc_span::{FileName, Span};

use crate::catalogue::Catalogue;
use crate::{Found, color};

const NO_RAW_COLOR: &str = "design/no-raw-color";
const NO_INLINE_TEXT_STYLE: &str = "design/no-inline-text-style";
const TAP_TARGET_MIN: &str = "design/tap-target-min";
const ATOMS_LOCATION: &str = "design/atoms-location";
const NO_PURE_SURFACE: &str = "design/no-pure-surface";
const MIN_BODY_FONT_SIZE: &str = "design/min-body-font-size";

/// The `Color` constructors that take channels.
const COLOR_CONSTRUCTORS: [&str; 5] = [
    "from_rgb",
    "from_rgba",
    "from_rgb8",
    "from_rgba8",
    "from_linear_rgba",
];
/// Interactive widgets that belong in the atoms directory.
const ATOMS: [&str; 9] = [
    "button",
    "text_input",
    "pick_list",
    "checkbox",
    "toggler",
    "slider",
    "vertical_slider",
    "radio",
    "text_editor",
];
const ATOM_TYPES: [&str; 9] = [
    "Button",
    "TextInput",
    "PickList",
    "Checkbox",
    "Toggler",
    "Slider",
    "VerticalSlider",
    "Radio",
    "TextEditor",
];
/// Widgets that are a tap target.
const TAP_TARGETS: [&str; 2] = ["Button", "MouseArea"];

/// The path of an item of an `iced*` crate, as segments (`["Color", "from_rgb"]`), or `None` for
/// an item of any other crate.
fn iced_item(cx: &LateContext<'_>, id: DefId) -> Option<Vec<String>> {
    if !cx.tcx.crate_name(id.krate).as_str().starts_with("iced") {
        return None;
    }
    let path = cx.tcx.def_path_str(id);
    Some(
        path.replace(['<', '>'], "")
            .split("::")
            .skip(1)
            .map(str::to_owned)
            .collect(),
    )
}

/// The last `count` segments of an iced item.
fn tail(path: &[String], count: usize) -> Vec<&str> {
    path.iter()
        .skip(path.len().saturating_sub(count))
        .map(String::as_str)
        .collect()
}

/// The item a call or a method call resolves to.
fn callee(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<DefId> {
    match expr.kind {
        ExprKind::Call(function, _) => match function.kind {
            ExprKind::Path(ref qpath) => match cx.qpath_res(qpath, function.hir_id) {
                Res::Def(DefKind::Fn | DefKind::AssocFn | DefKind::Ctor(..), id) => Some(id),
                _ => None,
            },
            _ => None,
        },
        ExprKind::MethodCall(..) => cx.typeck_results().type_dependent_def_id(expr.hir_id),
        _ => None,
    }
}

/// The path of the iced item `expr` is a path to (an associated const such as `Color::BLACK`).
fn const_path(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<Vec<String>> {
    let ExprKind::Path(ref qpath) = expr.kind else {
        return None;
    };
    match cx.qpath_res(qpath, expr.hir_id) {
        Res::Def(DefKind::AssocConst | DefKind::Const, id) => iced_item(cx, id),
        _ => None,
    }
}

/// The name of the iced type of `expr`, references peeled.
fn iced_type(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<String> {
    let ty = cx.typeck_results().expr_ty_adjusted(expr).peel_refs();
    match ty.kind() {
        TyKind::Adt(adt, _) => iced_item(cx, adt.did()).and_then(|path| path.last().cloned()),
        _ => None,
    }
}

/// The number a literal expression is, looking through a minus sign, `.into()` and the tuple
/// constructors `Pixels(..)` and `Length::Fixed(..)`.
fn number(expr: &Expr<'_>) -> Option<f64> {
    match expr.kind {
        ExprKind::Lit(lit) => match lit.node {
            LitKind::Int(value, _) => Some(value.get() as f64),
            LitKind::Float(symbol, _) => symbol.as_str().replace('_', "").parse().ok(),
            _ => None,
        },
        ExprKind::Unary(UnOp::Neg, inner) => number(inner).map(|value| -value),
        ExprKind::Call(_, [inner]) | ExprKind::MethodCall(_, inner, [], _) => number(inner),
        _ => None,
    }
}

/// The file `span` is in, absolute, after macro expansion is undone.
fn file(cx: &LateContext<'_>, span: Span) -> PathBuf {
    let span = span.source_callsite();
    let source_map = cx.sess().source_map();
    let name = source_map.lookup_char_pos(span.lo()).file.name.clone();
    let path = match &name {
        FileName::Real(real) => real
            .local_path()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default(),
        other => PathBuf::from(format!("{other:?}")),
    };
    if path.is_absolute() {
        path.canonicalize().unwrap_or(path)
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&path))
            .unwrap_or(path)
    }
}

/// Where a finding is reported: the macro call that produced the expression, when there is one.
fn site(span: Span) -> Span {
    span.source_callsite()
}

/// The color a literal expression stands for, when it is one: a call of a `Color` constructor
/// or a `color!` call with literal channels, a `Color { .. }` literal, or `Color::BLACK`/`WHITE`.
/// The second item says whether the value is known: a computed color is `None`.
struct Colored {
    span: Span,
    value: Option<String>,
}

fn color_of(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<Colored> {
    let span = site(expr.span);
    if expr.span.from_expansion() {
        // `color!(0x112233)` expands to a call with computed channels: read the literal from
        // the call site instead.
        let snippet = cx.sess().source_map().span_to_snippet(span).ok()?;
        if let Some(arguments) = snippet
            .strip_prefix("color!")
            .or_else(|| snippet.split("::color!").nth(1))
        {
            let inner = arguments
                .trim()
                .trim_start_matches(['(', '[', '{'])
                .trim_end_matches([')', ']', '}']);
            let literal = inner.split(',').next().unwrap_or_default();
            let value = color::from_literal(literal);
            let alpha = inner
                .split(',')
                .nth(1)
                .and_then(|a| a.trim().parse::<f64>().ok());
            let value = match (value, alpha) {
                (Some(hex), Some(a)) if hex.len() == 7 && (a - 1.0).abs() > f64::EPSILON => {
                    Some(format!("{hex}{:02x}", (a * 255.0).round() as u8))
                }
                (value, _) => value,
            };
            return Some(Colored { span, value });
        }
    }
    if let Some(id) = callee(cx, expr)
        && let Some(path) = iced_item(cx, id)
        && let [owner, name] = tail(&path, 2)[..]
        && owner == "Color"
        && COLOR_CONSTRUCTORS.contains(&name)
        && let ExprKind::Call(_, arguments) = expr.kind
    {
        let channels: Option<Vec<f64>> = arguments.iter().map(number).collect();
        let value = channels.and_then(|channels| channel_hex(name, &channels));
        return Some(Colored { span, value });
    }
    if let ExprKind::Struct(_, fields, _) = expr.kind
        && iced_type(cx, expr).as_deref() == Some("Color")
    {
        let channel = |name: &str| {
            fields
                .iter()
                .find(|f| f.ident.as_str() == name)
                .and_then(|f| number(f.expr))
        };
        let value = match (channel("r"), channel("g"), channel("b")) {
            (Some(r), Some(g), Some(b)) => Some(color::hex(
                r * 255.0,
                g * 255.0,
                b * 255.0,
                channel("a").unwrap_or(1.0) * 255.0,
            )),
            _ => None,
        };
        return Some(Colored { span, value });
    }
    if let Some(path) = const_path(cx, expr)
        && let [owner, name] = tail(&path, 2)[..]
        && owner == "Color"
    {
        let value = match name {
            "BLACK" => Some("#000000".to_owned()),
            "WHITE" => Some("#ffffff".to_owned()),
            _ => None,
        };
        // `Color::TRANSPARENT` is not a color anybody picked.
        return value.map(|value| Colored {
            span,
            value: Some(value),
        });
    }
    None
}

/// The hex of the channels given to the constructor `name`.
fn channel_hex(name: &str, channels: &[f64]) -> Option<String> {
    match (name, channels) {
        ("from_rgb8", [r, g, b]) => Some(color::hex(*r, *g, *b, 255.0)),
        ("from_rgba8", [r, g, b, a]) => Some(color::hex(*r, *g, *b, a * 255.0)),
        ("from_rgb", [r, g, b]) => Some(color::hex(r * 255.0, g * 255.0, b * 255.0, 255.0)),
        ("from_rgba", [r, g, b, a]) => Some(color::hex(r * 255.0, g * 255.0, b * 255.0, a * 255.0)),
        _ => None,
    }
}

/// The color an expression passed as a background is, looking through `Some`, `.into()` and the
/// `Background` constructors.
fn background_color(cx: &LateContext<'_>, expr: &Expr<'_>) -> Option<Colored> {
    if let Some(colored) = color_of(cx, expr) {
        return Some(colored);
    }
    match expr.kind {
        ExprKind::Call(_, [inner]) | ExprKind::MethodCall(_, inner, [], _) => {
            background_color(cx, inner)
        }
        _ => None,
    }
}

pub fn expression(
    cx: &LateContext<'_>,
    catalogue: &Catalogue,
    allowed: &HashSet<String>,
    expr: &Expr<'_>,
) -> Vec<Found> {
    let mut found = Vec::new();
    let path = file(cx, expr.span);
    let exempt = |rule: &str, layer: &str| {
        catalogue
            .rule(rule)
            .is_some_and(|r| catalogue.in_layer(&path, &r.list(layer)))
    };

    // design/no-raw-color
    if catalogue.rule(NO_RAW_COLOR).is_some()
        && !exempt(NO_RAW_COLOR, "theme_layer")
        && let Some(colored) = color_of(cx, expr)
        && colored
            .value
            .as_ref()
            .is_none_or(|hex| !allowed.contains(hex))
    {
        let what = colored.value.map_or_else(
            || "a computed color".to_owned(),
            |hex| format!("the color {hex}"),
        );
        found.push(Found {
            rule: NO_RAW_COLOR,
            span: colored.span,
            message: format!("{what} is not a design token value"),
            hint: "use a color from the theme layer instead of a literal".to_owned(),
        });
    }

    // design/no-pure-surface
    if catalogue.rule(NO_PURE_SURFACE).is_some() && !exempt(NO_RAW_COLOR, "theme_layer") {
        for surface in surfaces(cx, expr) {
            if let Some(colored) = background_color(cx, surface)
                && colored.value.as_deref().is_some_and(color::is_pure)
            {
                found.push(Found {
                    rule: NO_PURE_SURFACE,
                    span: colored.span,
                    message: "a pure black or white surface".to_owned(),
                    hint: "tint the surface with a background token instead".to_owned(),
                });
            }
        }
    }

    // design/no-inline-text-style and design/min-body-font-size
    if !exempt(NO_INLINE_TEXT_STYLE, "typography_layer") {
        text_style(cx, catalogue, expr, &mut found);
    }

    // design/tap-target-min
    if let Some(rule) = catalogue.rule(TAP_TARGET_MIN)
        && let ExprKind::MethodCall(segment, receiver, [argument], _) = expr.kind
        && matches!(segment.ident.as_str(), "width" | "height")
        && iced_type(cx, receiver).is_some_and(|name| TAP_TARGETS.contains(&name.as_str()))
        && let Some(size) = number(argument)
        && let Some(min) = rule.number("min")
        && size < min
    {
        found.push(Found {
            rule: TAP_TARGET_MIN,
            span: site(expr.span),
            message: format!(
                "a tap target {size} {} is below the minimum of {min}",
                segment.ident
            ),
            hint: format!("make the {} at least {min}", segment.ident),
        });
    }

    // design/atoms-location
    if let Some(rule) = catalogue.rule(ATOMS_LOCATION)
        && let Some(atoms_dir) = rule.text("atoms_dir")
        && !catalogue.in_layer(&path, &[atoms_dir])
        && let Some(id) = callee(cx, expr)
        && matches!(expr.kind, ExprKind::Call(..))
        && let Some(item) = iced_item(cx, id)
        && let raw = match tail(&item, 2)[..] {
            [owner, "new"] => ATOM_TYPES.contains(&owner),
            [.., name] => ATOMS.contains(&name),
            [] => false,
        }
        && raw
    {
        found.push(Found {
            rule: ATOMS_LOCATION,
            span: site(expr.span),
            message: format!(
                "a raw iced `{}` outside the atoms directory",
                item.join("::")
            ),
            hint: "wrap it in a component in the atoms directory and use that".to_owned(),
        });
    }
    found
}

/// The expressions of `expr` that are a surface background: the argument of `.background(..)`,
/// `Background::Color(..)` and `Background::from(..)`, and the value of a `background:` field.
fn surfaces<'a>(cx: &LateContext<'_>, expr: &'a Expr<'a>) -> Vec<&'a Expr<'a>> {
    match expr.kind {
        ExprKind::MethodCall(segment, _, [argument], _)
            if segment.ident.as_str() == "background" =>
        {
            vec![argument]
        }
        // Whatever builds a `Background`: `Background::Color(c)`, `Background::from(c)`, `c.into()`.
        ExprKind::Call(_, [argument]) | ExprKind::MethodCall(_, argument, [], _)
            if iced_type(cx, expr).as_deref() == Some("Background") =>
        {
            vec![argument]
        }
        ExprKind::Struct(_, fields, _) => fields
            .iter()
            .filter(|field| field.ident.as_str() == "background")
            .map(|field| field.expr)
            .collect(),
        _ => Vec::new(),
    }
}

fn text_style(
    cx: &LateContext<'_>,
    catalogue: &Catalogue,
    expr: &Expr<'_>,
    found: &mut Vec<Found>,
) {
    if let Some(rule) = catalogue.rule(NO_INLINE_TEXT_STYLE) {
        let _ = rule;
        match expr.kind {
            ExprKind::MethodCall(segment, receiver, [argument], _)
                if segment.ident.as_str() == "size" && iced_type(cx, receiver).is_some() =>
            {
                if let Some(size) = number(argument) {
                    found.push(Found {
                        rule: NO_INLINE_TEXT_STYLE,
                        span: site(expr.span),
                        message: format!("the text size {size} is a literal"),
                        hint: "take the size from the typography layer".to_owned(),
                    });
                    if let Some(min) = catalogue
                        .rule(MIN_BODY_FONT_SIZE)
                        .and_then(|r| r.number("min"))
                        && size < min
                    {
                        found.push(Found {
                            rule: MIN_BODY_FONT_SIZE,
                            span: site(expr.span),
                            message: format!("the text size {size} is below the minimum of {min}"),
                            hint: format!("use at least {min}"),
                        });
                    }
                }
            }
            ExprKind::Struct(..) if iced_type(cx, expr).as_deref() == Some("Font") => {
                found.push(Found {
                    rule: NO_INLINE_TEXT_STYLE,
                    span: site(expr.span),
                    message: "a `Font` literal".to_owned(),
                    hint: "take the font from the typography layer".to_owned(),
                })
            }
            ExprKind::Call(..)
                if callee(cx, expr)
                    .and_then(|id| iced_item(cx, id))
                    .is_some_and(|path| tail(&path, 2) == ["Font", "with_name"]) =>
            {
                found.push(Found {
                    rule: NO_INLINE_TEXT_STYLE,
                    span: site(expr.span),
                    message: "a font chosen by name".to_owned(),
                    hint: "take the font from the typography layer".to_owned(),
                })
            }
            _ => {}
        }
    }
}
