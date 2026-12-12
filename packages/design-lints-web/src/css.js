// The checks both plugins share. They run over declarations (a property and a value), found in
// a stylesheet by Stylelint and in style objects, CSS-in-JS templates and Tailwind classes by
// ESLint. A check returns `{ rule, message }` entries; the caller decides where to report.

import valueParser from "postcss-value-parser";

const COLOR_FUNCTIONS = new Set([
  "rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color",
]);

// The CSS named colors (`transparent` and `currentcolor` carry no color of their own).
const NAMED_COLORS = new Set(
  (
    "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet " +
    "brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan " +
    "darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta " +
    "darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue " +
    "darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey " +
    "dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray " +
    "green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush " +
    "lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray " +
    "lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray " +
    "lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon " +
    "mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue " +
    "mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin " +
    "navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen " +
    "paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple " +
    "rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna " +
    "silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle " +
    "tomato turquoise violet wheat white whitesmoke yellow yellowgreen"
  ).split(" "),
);

const HEX = /^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;

/** Normalises a hex literal so `#FFF` and `#ffffff` compare equal. */
export function normaliseHex(hex) {
  const lower = hex.toLowerCase();
  if (lower.length === 4 || lower.length === 5) {
    return `#${[...lower.slice(1)].map((c) => c + c).join("")}`;
  }
  return lower;
}

/** The color literals in a CSS value; token references (`var(--x)`, theme keys) are not. */
export function colorLiterals(value) {
  const found = [];
  valueParser(String(value)).walk((node) => {
    if (node.type === "word") {
      if (HEX.test(node.value) || NAMED_COLORS.has(node.value.toLowerCase())) {
        found.push(node.value);
      }
    } else if (node.type === "function") {
      const name = node.value.toLowerCase();
      if (COLOR_FUNCTIONS.has(name)) {
        found.push(valueParser.stringify(node));
        return false; // its arguments are part of this literal
      }
      if (name === "var" || name === "theme" || name === "token") return false;
    }
    return undefined;
  });
  return found;
}

const TEXT_PROPS = new Set(["font-size", "font-family", "font-weight", "font"]);

/** `fontSize` and `font-size` are the same property. */
export function kebab(prop) {
  return prop.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`).toLowerCase();
}

const isToken = (value) => /^\s*(var|theme|token)\(/.test(String(value));

/** Pixels in a length (`16px`, `1rem` at 16px, a bare number); `null` when it is not one. */
export function pixels(value) {
  const match = /^\s*(-?\d*\.?\d+)\s*(px|rem|em)?\s*$/i.exec(String(value));
  if (!match) return null;
  const n = Number.parseFloat(match[1]);
  return match[2] && match[2].toLowerCase() !== "px" ? n * 16 : n;
}

/**
 * Checks one block of declarations: `decls` is `[{ prop, value }]`, `selector` the rule's
 * selector when known. `params` maps a catalogue rule id to its parameters; a rule the
 * catalogue does not list is off.
 */
export function checkBlock(decls, selector, params) {
  const out = [];
  const on = (id) => params[id] !== undefined;
  const props = decls.map((d) => ({ ...d, prop: kebab(d.prop) }));
  const find = (re) => props.filter((d) => re.test(d.prop));

  for (const d of props) {
    if (on("design/no-raw-color") && !isToken(d.value)) {
      const allowed = new Set(params["design/no-raw-color"].allowed_colors ?? []);
      for (const literal of colorLiterals(d.value)) {
        if (HEX.test(literal) && allowed.has(normaliseHex(literal))) continue;
        out.push({
          rule: "design/no-raw-color",
          decl: d,
          message: `\`${literal}\` is a color literal; use a design token (var(--…))`,
        });
      }
    }
    if (on("design/no-inline-text-style") && TEXT_PROPS.has(d.prop) && !isToken(d.value)) {
      out.push({
        rule: "design/no-inline-text-style",
        decl: d,
        message: `\`${d.prop}: ${d.value}\` styles text outside the typography layer; use a text style`,
      });
    }
  }

  if (on("design/no-gradient-text")) {
    const clipsText = find(/^(-webkit-)?background-clip$/).some((d) => /\btext\b/i.test(d.value));
    const gradient = find(/^background(-image)?$/).find((d) => /gradient\(/i.test(d.value));
    if (clipsText && gradient) {
      out.push({
        rule: "design/no-gradient-text",
        decl: gradient,
        message: "gradient-filled text; use a solid token color",
      });
    }
  }

  if (on("design/no-side-stripe-border")) {
    for (const d of find(/^border-(left|right|inline-start|inline-end)(-width)?$/)) {
      const width = /(\d*\.?\d+)px/.exec(d.value);
      if (width && Number.parseFloat(width[1]) >= 3 && !/^(none|0)$/i.test(d.value.trim())) {
        out.push({
          rule: "design/no-side-stripe-border",
          decl: d,
          message: "a thick border on one side is a decorative accent stripe; drop it or use a token surface",
        });
      }
    }
  }

  if (on("design/no-bounce-easing")) {
    for (const d of find(/^(transition|animation)(-timing-function)?$/)) {
      const value = d.value;
      const beziers = [...String(value).matchAll(/cubic-bezier\(([^)]*)\)/gi)].map((m) =>
        m[1].split(",").map((n) => Number.parseFloat(n)),
      );
      const overshoot = beziers.some((b) => b.length === 4 && (b[1] < 0 || b[1] > 1 || b[3] < 0 || b[3] > 1));
      if (overshoot || /bounce|elastic/i.test(value)) {
        out.push({
          rule: "design/no-bounce-easing",
          decl: d,
          message: "bounce or elastic easing; use a standard ease",
        });
      }
    }
  }

  if (on("design/no-pure-surface")) {
    for (const d of find(/^background(-color)?$/)) {
      if (isToken(d.value)) continue;
      if (colorLiterals(d.value).some((c) => /^(#000(000)?|#fff(fff)?|black|white)$/i.test(c))) {
        out.push({
          rule: "design/no-pure-surface",
          decl: d,
          message: "a pure #000 or #fff surface; use a tinted token surface",
        });
      }
    }
  }

  if (on("design/min-body-font-size") && selector && /(^|[\s,>+~])(body|html|p)(?=$|[\s,.:#[>+~])/i.test(selector)) {
    const min = params["design/min-body-font-size"].min;
    for (const d of find(/^font-size$/)) {
      const px = pixels(d.value);
      if (px !== null && px < min) {
        out.push({
          rule: "design/min-body-font-size",
          decl: d,
          message: `body text of ${d.value} is below the ${min}px minimum`,
        });
      }
    }
  }

  return out;
}

const INTERACTIVE = /(^|[\s,>+~])(button|a|input|select|textarea|summary)(?=$|[\s,.:#>+~[])|\[role=["']?(button|link|checkbox|tab|menuitem)/i;

/** The tap-target check over a block that styles an interactive element: its literal sizes. */
export function checkTapTarget(decls, min) {
  const out = [];
  for (const d of decls) {
    if (!/^(min-)?(width|height)$/.test(kebab(d.prop))) continue;
    const px = pixels(d.value);
    if (px !== null && px < min) {
      out.push({
        rule: "design/tap-target-min",
        decl: d,
        message: `${d.prop}: ${d.value} is below the ${min}px minimum tap target`,
      });
    }
  }
  return out;
}

/** Whether a selector styles an interactive element. */
export const isInteractiveSelector = (selector) => INTERACTIVE.test(selector);
