# foxden-script

A small language for writing FoxDen lighting effects. An effect is a JSON file. FoxDen runs it once
per frame for every LED on every device and turns the result into colours. You can write effects
by hand, and AI assistants can write them through FoxDen's MCP server.

The language is deliberately limited. It has no loops, no variables you can reassign, and no way to
reach files, the network or the rest of the system. Every effect finishes in a bounded amount of
work per frame, and a broken effect produces dark LEDs and an error message, never a crash.

## Contents

- [A first effect](#a-first-effect)
- [How an effect runs](#how-an-effect-runs)
- [The effect file](#the-effect-file)
- [Expressions](#expressions)
- [Inputs](#inputs)
- [Functions](#functions)
- [Parameters](#parameters)
- [State](#state)
- [Particles](#particles)
- [Output, errors and limits](#output-errors-and-limits)
- [Worked examples](#worked-examples)
- [Using it from Rust](#using-it-from-rust)

## A first effect

```json
{
  "name": "rainbow_wave",
  "label": "Rainbow wave",
  "params": [
    {"name": "speed", "label": "Speed", "type": "range", "min": 0, "max": 2, "step": 0.05, "default": 0.5}
  ],
  "color": "hsv(x - t * speed, 1, 1)"
}
```

`color` is evaluated for each LED. `x` is the LED's horizontal position on FoxDen's canvas, from 0
at the left to 1 at the right. `t` is the time in seconds. `hsv` builds a colour from hue,
saturation and value, with the hue measured in turns, so the hue goes once round the colour wheel
across the canvas and drifts as time passes. `speed` is a parameter: it shows up in FoxDen as a
slider, and the expression reads its current value.

## How an effect runs

Each frame FoxDen:

1. sets the frame inputs: time, audio, sensors, key presses;
2. computes the `let` values, once for the whole frame;
3. moves, removes, creates and draws particles, if the effect has an `emitter`;
4. for each LED, sets the LED inputs (position, device, key, press), then updates the LED's
   `state`, then computes `vars`, then `color` and `alpha`, and finally draws the particles on top.

Inside `let`, `vars`, `state`, and the particle `spawn` and `update` blocks, the order you write
entries in does not matter. FoxDen works out which entries depend on which and evaluates them in
that order. If two entries depend on each other, the effect is rejected.

What each part can read:

| Part | Can read |
| --- | --- |
| `let` | constants, frame inputs, parameters, other `let` values |
| `state` `init` | the above, plus LED inputs |
| `state` `next` | the above, plus every state value from the previous frame |
| `vars` | the above, plus this frame's state values and other `vars` |
| `color`, `alpha` | the above, plus `vars` |
| `emitter.rate` | constants, frame inputs, parameters, `let` values |
| particle expressions | constants, frame inputs, parameters, `let` values, particle fields |

If an expression reads something its part cannot see, the error message says so, for example
"`x` is a per-LED input; `let` runs once per frame, so use it in `vars` instead".

## The effect file

| Field | Required | Meaning |
| --- | --- | --- |
| `name` | yes | Identifier: 2 to 40 characters of `a-z`, `0-9` and `_`, starting with a letter. FoxDen uses it as the effect kind, so it must not match a built-in effect. |
| `label` | no | Name shown in the UI, up to 60 characters. Defaults to `name`. |
| `description` | no | Up to 500 characters. |
| `params` | no | Up to 16 user controls. See [Parameters](#parameters). |
| `let` | no | Object of name to expression, computed once per frame. Up to 32. |
| `state` | no | Object of name to `{"init", "next"}`, kept per LED across frames. Up to 8. |
| `vars` | no | Object of name to expression, computed per LED. Up to 32. |
| `color` | yes, unless there is an `emitter` | Colour expression per LED. |
| `alpha` | no | Number expression per LED, 0 to 1. How opaque the effect is when used as a layer. Defaults to 1, or 0 when there is an emitter and no `color`. |
| `emitter` | no | Particle system. See [Particles](#particles). |

Unknown fields are errors, which catches typos such as `colour`. Any expression can also be given
as a plain JSON number or boolean: `"alpha": 0.5` means the same as `"alpha": "0.5"`.

Your own names (parameters, `let`, `vars`, `state`, particle fields) are 1 to 32 characters of
`a-z`, `0-9` and `_`, starting with a letter or `_`. They cannot reuse any built-in input,
constant or particle field name (the full list is under
[Output, errors and limits](#output-errors-and-limits)). Parameters also cannot be called `name`
or `kind`, because FoxDen stores parameter values next to those keys.

## Expressions

### Types

There are two types: numbers (32-bit floats) and colours (three channels, red, green and blue,
each nominally 0 to 1). Every expression has one type, checked when the effect is compiled. Using
a colour where a number belongs, or the other way round, is an error that points at the exact
character.

### Literals

| Literal | Example | Notes |
| --- | --- | --- |
| Number | `12`, `0.5`, `.5`, `1e-3` | |
| Colour | `#ff8000` | Exactly six hex digits. |
| Text | `'W'`, `"cpu/package"` | Only as the argument of `key()`, `device()`, `temp()` and `hex()`, or compared with a choice parameter. Single quotes are easier inside JSON. |
| Boolean | `true`, `false` | The numbers 1 and 0. |

### Operators

From lowest to highest precedence:

| Operators | Meaning |
| --- | --- |
| `c ? a : b` | If `c` then `a` else `b`. Only the chosen side is evaluated. `a` and `b` must have the same type. Groups to the right, so `a ? b : c ? d : e` works as expected. |
| `\|\|` | Or. Gives 1 or 0. |
| `&&` | And. Gives 1 or 0. Both sides are always evaluated. |
| `==` `!=` | Equal, not equal. Numbers only. |
| `<` `<=` `>` `>=` | Comparisons. Numbers only. |
| `+` `-` | Add, subtract. |
| `*` `/` `%` | Multiply, divide, floored remainder (`-1 % 4` is 3). |
| `-` `!` `+` | Negate, not, plus (prefix). |

A number counts as true when it is neither 0 nor NaN. There is no `^`: use `pow(a, b)`.

With colours you can add and subtract two colours, multiply two colours channel by channel,
multiply or divide a colour by a number, and negate a colour. Adding a number to a colour is an
error; write `c + grey(0.1)` instead. Colours cannot be compared directly; compare `luma(c)` or a
channel such as `r(c)`.

Expressions can be up to 1000 characters and nest up to 32 levels deep.

### Constants

`pi`, `tau` (2 pi), `true` (1), `false` (0), and the device kinds for comparing with `kind`:
`motherboard` (0), `memory` (1), `gpu` (2), `keyboard` (3), `mouse` (4), `strip` (5), `other` (6).

## Inputs

### Frame inputs

These are the same for every LED in a frame.

| Name | Meaning |
| --- | --- |
| `t` | Seconds since the effect started. |
| `dt` | Seconds since the previous frame, between 0 and 0.5. |
| `level` | Overall audio level, 0 to 1. |
| `beat` | Jumps to 1 on a detected beat, then decays toward 0 (by a factor of e every sixth of a second). |
| `battery` | Charge of the lowest battery FoxDen knows, in percent. NaN if there is none. |
| `charging` | 1 while that battery is charging, otherwise 0. |
| `hour` | Local wall-clock time in hours, 0 to 24 with fractions: 13.5 is half past one in the afternoon. |
| `presses` | Number of key presses less than one second old. |
| `band(i)` | Audio band `i`, 0 (lowest) to 15 (highest), each 0 to 1. `i` is rounded down and clamped. |
| `audio(p)` | Bands blended by position: `audio(0)` is band 0, `audio(1)` is band 15, `audio(0.5)` lies between bands 7 and 8. Handy as `audio(x)`. |
| `temp('cpu/package')` | Temperature of a sensor in degrees Celsius, NaN if FoxDen has no such sensor. The id must be literal text. An effect can read up to 16 sensors. |

### LED inputs

These differ per LED. They can be read in `state`, `vars`, `color` and `alpha`.

| Name | Meaning |
| --- | --- |
| `x`, `y` | Position on the canvas, 0 to 1. `x` 0 is the left edge. `y` 0 is the **top** and 1 the bottom, so height above the bottom is `1 - y`. |
| `index` | The LED's index within its device. |
| `device` | Which device the LED belongs to. Compare it with `device('device id')`. |
| `kind` | The device kind. Compare it with `keyboard`, `mouse` and the other kind constants. |
| `key` | Key code of the key this LED sits under, 0 if none. Compare it with `key('W')`. |
| `press` | 1 at the moment this LED's key is pressed, falling evenly to 0 over one second. A press counts for every LED inside the pressed key's rectangle. |
| `press_age` | Seconds since the newest press that covers this LED, or 999 if there is none. |
| `cover` | How much of this LED the particles cover this frame, 0 to 1. Always 0 without an emitter. |
| `ripple(speed, width, fade)` | Rings spreading out from every recent key press. For each press the ring sits at distance `age * speed` in canvas units and is `width` thick on each side. It fades out over `fade` seconds. The result is the brightest ring at this LED, 0 to 1. |

## Functions

All arguments are numbers unless noted.

| Function | Result |
| --- | --- |
| `sin`, `cos`, `tan`, `asin`, `acos`, `atan` | Trigonometry, in radians. |
| `atan2(y, x)` | Angle of the point (x, y). |
| `hypot(a, b)` | `sqrt(a*a + b*b)`. |
| `abs`, `floor`, `ceil`, `round`, `fract`, `sign` | The usual. `fract(2.25)` is 0.25. |
| `sqrt`, `exp`, `log`, `pow(a, b)` | `log` is the natural logarithm. |
| `mod(a, b)` | Floored remainder, the same as `a % b`. |
| `min(a, b, ...)`, `max(a, b, ...)` | 2 to 16 arguments. |
| `clamp(v, lo, hi)` | `v` limited to `lo..hi`. |
| `step(edge, v)` | 1 if `v >= edge`, else 0. |
| `smoothstep(e0, e1, v)` | Smooth 0-to-1 curve as `v` goes from `e0` to `e1`. `e0` may be larger than `e1` for a falling curve. |
| `mix(a, b, t)`, `lerp(a, b, t)` | `a + (b - a) * t`. `a` and `b` may be two numbers or two colours. |
| `tri(v)` | Triangle wave: 0 at whole numbers, 1 halfway between. |
| `isnan(v)` | 1 if `v` is NaN or infinite. |
| `fallback(v, d)` | `v` if it is a finite number, otherwise `d`. |
| `if(c, a, b)` | The same as `c ? a : b`. |
| `noise(x[, y[, z]])` | Smooth noise, 0 to 1, with features about one unit apart. The same inputs always give the same result. |
| `fbm(x[, y[, z]])` | Four layers of noise at increasing detail, 0 to 1. |
| `hash(a[, b[, c]])` | A fixed pseudo-random number 0 to 1 from the exact values given. Round inputs first for blocky patterns: `hash(floor(x * 8), floor(t * 4))`. |
| `rand()` | Pseudo-random 0 to 1. See below. |
| `hsv(h, s, v)` | Colour from hue in turns (0 red, 1/3 green, 2/3 blue; wraps), saturation and value. |
| `rgb(r, g, b)` | Colour from channels 0 to 1. |
| `rgb255(r, g, b)` | Colour from channels 0 to 255. |
| `hex('#rrggbb')` | Colour from text. A bare `#rrggbb` works too. |
| `grey(v)`, `gray(v)` | `rgb(v, v, v)`. |
| `r(c)`, `g(c)`, `b(c)` | One channel of a colour. |
| `luma(c)` | Perceived brightness of a colour, 0 to 1. |
| `gradient(t, c1, c2, ...)` | Colour along evenly spaced stops: `c1` at 0, the last colour at 1. `t` is clamped. Up to 15 colours. |
| `palette(t, c1, c2, ...)` | Like `gradient`, but cyclic: `t` wraps every 1 and the last colour blends back into the first. |
| `key('name')` | Key code for a FoxDen key name such as `'W'`, `'Space'`, `'Enter'`, `'Esc'`. An unknown name is an error. |
| `device('id')` | The number `device` holds for that device id. |

`rand()` gives a new number at every place it is written, and also:

- in `let` and `emitter.rate`, once per frame;
- in `state`, `vars`, `color` and `alpha`, once per LED per frame, so it flickers;
- in particle `spawn`, once per new particle;
- in particle `update` and drawing, once per particle per frame.

Runs are repeatable: the same effect fed the same frames gives the same output. For a random value
that stays put, use `hash(index, device)` for LEDs or the `seed` field for particles.

Your own names may match a function name: a value called `b` is fine, and `b(c)` still calls the
function.

## Parameters

Parameters are the controls FoxDen shows for an effect. Each has a `name` (used in expressions), a
`label`, a `type` and an optional `default`.

| Type | Extra fields | Default if omitted | In expressions | Accepted values |
| --- | --- | --- | --- | --- |
| `range` | `min`, `max`, `step` (defaults to a hundredth of the range) | `min` | the number | numbers, clamped to `min..max` |
| `color` | | `"#ffffff"` | a colour | `"#rrggbb"` or `[r, g, b]` with 0 to 255 channels |
| `choice` | `options`: 1 to 16 distinct texts | the first option | the option's index, from 0 | the option's text or its index |
| `toggle` | | `false` | 1 or 0 | `true`, `false` or a number |

A missing or unusable value falls back to the default. The default of a `range` must lie between
`min` and `max`.

Compare a choice by its text: `mode == 'storm'`. FoxDen checks the text against the options when
it compiles the effect, so a typo is an error, not a silent mismatch.

## State

State is memory kept for each LED from one frame to the next. Use it for anything that builds up
or fades out: key-press trails, peak markers, piles of snow.

```text
"state": {"heat": {"init": "0", "next": "max(heat - dt, press)"}}
```

- `init` gives the value before the first frame (default `"0"`). Its type, number or colour, is
  the state's type.
- `next` gives the new value. It runs every frame, including the first. It reads the previous
  frame's values of all states at once, so two states can swap values without interfering.
- If `next` produces NaN or infinity, the state is reset to `init` instead of staying broken.
- State resets when the number of LEDs changes, for example when a device is added, and when the
  effect is restarted.

Multiply rates by `dt` so the effect behaves the same at any frame rate.

## Particles

An `emitter` adds particles: small soft dots that are born, move and die. They are drawn over the
effect's `color`.

```text
"emitter": {
  "max": 200,
  "rate": "40",
  "spawn":  {"x": "rand()", "y": "-0.05", "vy": "0.2"},
  "update": {"y": "y + vy * dt"},
  "alive": "y < 1.05",
  "color": "#ffffff",
  "alpha": "1",
  "size": "size"
}
```

| Field | Default | Meaning |
| --- | --- | --- |
| `max` | 100 | Most particles alive at once, a whole number from 1 to 512. |
| `rate` | required | New particles per second. Fractions carry over between frames. |
| `spawn` | none | Starting values of fields. Fields not listed here start at their defaults. A name that is not a built-in field creates a custom field (up to 16). |
| `update` | none | New values of fields each frame. All entries read the values from before the update. |
| `alive` | always | The particle is removed when this is false. |
| `color` | `#ffffff` | Colour of the particle. |
| `alpha` | `1` | Opacity of the particle, 0 to 1. |
| `size` | `size` | Drawn radius in canvas units, at most 0.25. |

Built-in fields and their starting values: `x` 0.5, `y` 0.5, `vx` 0, `vy` 0, `life` 2, `size` 0.03,
`age`, `seed`. `age` is the time in seconds since the particle was born. `seed` is a random number
0 to 1 fixed for the particle's whole life. FoxDen sets both, and you cannot assign them.

Each frame, for every particle:

1. the `update` entries run;
2. FoxDen subtracts `dt` from `life` and adds `dt` to `age`;
3. the particle is removed if `life` is 0 or less, `alive` is false, `x` or `y` is outside -1 to 2,
   or any field is not a finite number.

After that, new particles are born and all particles are drawn. FoxDen does not move particles on
its own. `vx` and `vy` are ordinary fields, so motion has to be written out:
`"x": "x + vx * dt"`. Because `y` grows downward, a falling particle has a positive `vy`.

**Drawing.** Each particle is a soft disc with a bright centre and a smooth edge. FoxDen draws all
the discs into a grid of 96 by 48 cells covering the canvas, each disc on top of the earlier ones,
and every LED reads the grid at its position. A disc smaller than a grid cell is drawn one cell
wide, so tiny particles still show. The radius is measured in canvas units on both axes.

**Compositing.** The particles go over the LED's `color` and `alpha` as an opaque layer would. With
particle coverage `p` and background alpha `a`, the result's alpha is `p + a * (1 - p)`, and its
colour is the particles' colour blended over the background in proportion. When the effect has an
emitter but no `color`, the background is transparent and only the particles show, which is what
you want for a layer. The LED input `cover` lets the per-LED parts react to particles, for example
to let snow pile up where flakes land.

## Output, errors and limits

**Output.** For each LED the result is an RGB colour (each channel clamped to 0..1, then stored as
0 to 255) and an alpha clamped to 0..1. If the colour or alpha comes out NaN or infinite, that LED
is black with alpha 0. Dividing by zero never stops the effect; it only produces infinity or NaN.

**Errors.** Compiling checks the whole effect and reports every problem it finds, each with:

- `path`: where it is, such as `color`, `let.k`, `params[1].max`, `state.heat.next` or
  `emitter.update.vx`;
- `pos`: the character offset inside that expression, counted from 0, when the problem is inside
  an expression;
- `message`: what is wrong, in plain words.

**Budget.** Each frame may cost at most 400 000 operations. FoxDen estimates the worst-case cost
before running the frame. Most operations cost 1. `noise` costs 8 per argument and `fbm` 32 per
argument. The per-LED parts are paid once for every LED, and a desk setup often has 600 or more.
The particle parts are paid once for every particle, and drawing costs one unit per grid cell a
particle touches. A frame over budget is not drawn: the LEDs go dark and FoxDen reports the error.
To stay under, compute shared values in `let` rather than per LED.

**Limits.**

| Item | Limit |
| --- | --- |
| Effect JSON | 16 384 bytes |
| One expression | 1000 characters, nesting depth 32 |
| Parameters | 16, with up to 16 options per choice |
| `let`, `vars` | 32 each |
| `state` | 8 |
| Custom particle fields | 16 |
| Particles | 512 |
| Function arguments | 16 |
| Distinct sensors in `temp()` | 16 |
| Key presses considered per frame | 64 |

**Reserved names.** You cannot use these for your own values: `t dt level beat battery charging
hour presses x y index device kind key press press_age cover pi tau true false motherboard memory
gpu keyboard mouse strip other vx vy life size age seed`. Parameters also cannot be called `name`
or `kind`.

## Worked examples

The complete files are in `effects/`.

### Key ripple

```json
{
  "name": "key_ripple",
  "label": "Ripple on keys",
  "description": "Pressed keys light up and fade, and a ring spreads out from each press.",
  "params": [
    {"name": "base", "label": "Background", "type": "color", "default": "#100020"},
    {"name": "glow", "label": "Glow", "type": "color", "default": "#ff40c0"},
    {"name": "fade", "label": "Fade time", "type": "range", "min": 0.2, "max": 3, "step": 0.1, "default": 1},
    {"name": "speed", "label": "Ring speed", "type": "range", "min": 0.1, "max": 2, "step": 0.05, "default": 0.6},
    {"name": "rings", "label": "Rings", "type": "toggle", "default": true}
  ],
  "state": {
    "heat": {"init": "0", "next": "max(heat - dt / fade, press)"}
  },
  "vars": {
    "ring": "rings ? ripple(speed, 0.05, fade) : 0",
    "amount": "max(heat, ring * 0.7)"
  },
  "color": "mix(base, glow, amount)"
}
```

1. `heat` is per-LED memory. Each frame it drops by `dt / fade`, so it falls from 1 to 0 in `fade`
   seconds. `max(..., press)` snaps it back to 1 when the key under the LED is pressed.
2. `ring` asks for rings spreading out from every press at `speed` canvas units per second, 0.05
   thick, gone after `fade` seconds. The `rings` toggle switches them off by using 0 instead.
3. `amount` takes whichever is brighter, the key's own glow or a passing ring at 70 %.
4. `color` blends from the background colour to the glow colour by that amount.

### Temperature gauge

```json
{
  "name": "temp_gauge",
  "label": "CPU temperature",
  "description": "A bar from left to right that fills as the CPU warms up, blue when cool and red when hot. Pulses dim blue when the sensor is missing.",
  "params": [
    {"name": "cool", "label": "Cool at", "type": "range", "min": 20, "max": 60, "step": 1, "default": 40},
    {"name": "hot", "label": "Hot at", "type": "range", "min": 61, "max": 105, "step": 1, "default": 85}
  ],
  "let": {
    "c": "temp('cpu/package')",
    "f": "clamp((c - cool) / (hot - cool), 0, 1)",
    "missing": "isnan(c)"
  },
  "vars": {
    "scale": "gradient(x, #00a0ff, #00ff40, #ffc000, #ff0000)"
  },
  "color": "missing ? hsv(0.6, 1, 0.15 + 0.1 * sin(t * 3)) : (x <= f ? scale : scale * 0.08)"
}
```

1. The `let` block runs once per frame. `c` reads the CPU package sensor. `f` turns it into a
   fraction: 0 at the "cool" temperature, 1 at the "hot" one.
2. `missing` is 1 when the sensor does not exist, because `temp()` then returns NaN.
3. `scale` is the colour this LED would have if lit: blue at the left edge through green and amber
   to red at the right.
4. LEDs left of `f` show their scale colour, the rest show it at 8 % as a dim track. If the sensor
   is missing, everything pulses dim blue instead of showing a misleading bar.

### Snowfall

```json
{
  "name": "snowdrift",
  "label": "Snowdrift",
  "description": "Snowflakes drift down with the wind, wobble as they fall and pile up along the bottom edge.",
  "params": [
    {"name": "density", "label": "Density", "type": "range", "min": 0, "max": 3, "step": 0.05, "default": 1},
    {"name": "speed", "label": "Fall speed", "type": "range", "min": 0.1, "max": 3, "step": 0.05, "default": 1},
    {"name": "wind", "label": "Wind", "type": "range", "min": -1, "max": 1, "step": 0.05, "default": 0.2},
    {"name": "sky", "label": "Sky", "type": "color", "default": "#0a1430"},
    {"name": "flake", "label": "Snow", "type": "color", "default": "#ffffff"},
    {"name": "settle", "label": "Pile up", "type": "toggle", "default": true}
  ],
  "state": {
    "pile": {"init": "0", "next": "settle && y > 0.8 ? clamp(pile + cover * dt * 1.5 - dt * 0.03, 0, 1) : 0"}
  },
  "color": "mix(sky, flake, pile * 0.8)",
  "emitter": {
    "max": 300,
    "rate": "density * 40",
    "spawn": {
      "x": "rand() * 1.4 - 0.2",
      "y": "-0.05",
      "vy": "(0.15 + rand() * 0.1) * speed",
      "size": "0.02 + rand() * 0.025",
      "life": "30",
      "phase": "rand() * tau"
    },
    "update": {
      "x": "x + (wind * 0.3 + sin(age * 2 + phase) * 0.05) * dt",
      "y": "y + vy * dt"
    },
    "alive": "y < 1.05",
    "color": "flake",
    "alpha": "0.9"
  }
}
```

1. The emitter creates `density * 40` flakes per second, never more than 300 at once.
2. Each flake starts just above the top edge (`y` -0.05) at a random `x` from -0.2 to 1.2, so wind
   can carry flakes in from beyond the sides. Each gets its own fall speed, size, and a custom
   field `phase`.
3. Every frame a flake falls by `vy * dt` and drifts sideways with the wind. The sine term makes it
   sway, and `phase` keeps the flakes from swaying in step.
4. A flake is removed once it passes the bottom edge (`alive`), or after 30 seconds.
5. Per LED, `pile` grows on LEDs near the bottom (`y > 0.8`) while flakes pass over them (`cover`)
   and melts slowly. With the toggle off, it stays 0.
6. The background is the sky colour blended toward the snow colour by the pile, and the falling
   flakes are drawn over it.

### Fire

```json
{
  "name": "campfire",
  "label": "Campfire",
  "description": "Flickering flames rising from the bottom of the canvas.",
  "params": [
    {"name": "speed", "label": "Speed", "type": "range", "min": 0.1, "max": 4, "step": 0.05, "default": 1},
    {"name": "height", "label": "Flame height", "type": "range", "min": 0.2, "max": 1.5, "step": 0.05, "default": 0.8},
    {"name": "flame", "label": "Flame", "type": "choice", "options": ["classic", "blue"], "default": "classic"}
  ],
  "vars": {
    "rise": "1 - y",
    "flicker": "fbm(x * 5, y * 3 + t * speed * 1.5, t * 0.3)",
    "heat": "clamp(flicker * 1.4 - rise / height, 0, 1)"
  },
  "color": "flame == 'blue' ? gradient(heat, #000000, #001060, #2060ff, #c0e0ff) : gradient(heat, #000000, #800000, #ff4000, #ffb000, #fff0c0)"
}
```

1. `rise` is the height above the bottom edge.
2. `flicker` samples layered noise. Adding time to the vertical coordinate scrolls the pattern
   upward, and the third coordinate makes its shape change as it rises.
3. `heat` is the flicker minus a penalty that grows with height, so flames are hottest at the
   bottom and die out at around `height`.
4. The colour comes from a gradient that runs from black through red and orange to pale yellow, or
   through blues when the choice is set to `blue`.

### Audio bars

```json
{
  "name": "audio_bars",
  "label": "Audio bars",
  "description": "A spectrum analyser: each column is one slice of the sound, low notes on the left, with falling peak markers.",
  "params": [
    {"name": "gain", "label": "Gain", "type": "range", "min": 0.5, "max": 4, "step": 0.1, "default": 1.5},
    {"name": "low", "label": "Low colour", "type": "color", "default": "#00ff60"},
    {"name": "high", "label": "High colour", "type": "color", "default": "#ff2020"},
    {"name": "peaks", "label": "Peak markers", "type": "toggle", "default": true}
  ],
  "state": {
    "peak": {"init": "0", "next": "max(peak - dt * 0.4, clamp(audio(x) * gain, 0, 1))"}
  },
  "vars": {
    "h": "clamp(audio(x) * gain, 0, 1)",
    "up": "1 - y"
  },
  "color": "up < h ? gradient(up, low, mix(low, high, 0.5), high) : (peaks && abs(up - peak) < 0.06 ? #ffffff : #000000)"
}
```

1. `audio(x)` maps the canvas width onto the 16 bands, so low notes play on the left. `h` is the
   bar height.
2. An LED is part of the bar when its height above the bottom (`up`) is below `h`, and takes its
   colour from a gradient running up the bar.
3. `peak` remembers the highest recent bar height and falls slowly. LEDs at that height show a
   white marker.

## Using it from Rust

```text
let program = foxden_script::compile(&json, &|name| key_code(name))?;   // Err(Vec<Diag>)
let mut inst = program.instance(&values);           // values: Map of param name -> value
inst.run(&frame, &leds, &mut out)?;                 // out: Vec<([u8; 3], f32)>, one per LED
inst.set_values(&new_values);                        // keeps state and particles
```

- `validate(&json, keys)` returns the same diagnostics without keeping the program.
- `Program::uses()` says which inputs the effect reads (audio, keys, temps, battery, clock), so the
  host can skip gathering the rest. `Program::sensors()` lists the `temp()` sensor ids.
- `device_hash(id)` must be used to fill `LedIn::device`. It returns a 24-bit value, so it is exact
  as a float inside expressions.
- `preview(...)` runs an effect from t = 0 in fixed 1/30 s steps, without hardware, and returns
  each LED's colour at the requested times (at most 30 s, 64 times).
- `GUIDE` is the condensed reference served to assistants. `EXAMPLES` holds the files in
  `effects/`.
