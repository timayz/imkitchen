import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';

import { describe, expect, it } from 'vitest';

/**
 * No screen uses a colour, a font, a size of text, a distance or a corner
 * that is not a design token: every stylesheet takes them through `var()`,
 * from the properties styles/tokens.css is written with.
 */

const SRC = join(__dirname, '..');
/** Written from the tokens: what the others take their values from. */
const GENERATED = ['styles/tokens.css'];

function files(dir: string, ending: RegExp): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return files(path, ending);
    return ending.test(entry.name) ? [path] : [];
  });
}

interface Rule {
  file: string;
  selector: string;
  declarations: [property: string, value: string][];
}

function rules(path: string): Rule[] {
  const css = readFileSync(path, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
  return [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, body]) => ({
    file: relative(SRC, path),
    selector: selector!.trim(),
    declarations: body!
      .split(';')
      .map((declaration) => declaration.trim())
      .filter(Boolean)
      .map((declaration) => {
        const colon = declaration.indexOf(':');
        return [declaration.slice(0, colon).trim(), declaration.slice(colon + 1).trim()];
      }),
  }));
}

const stylesheets = files(SRC, /\.css$/).filter((path) => !GENERATED.includes(relative(SRC, path)));
const written = stylesheets.flatMap(rules);
const tokens = new Set(
  rules(join(SRC, 'styles/tokens.css')).flatMap((rule) =>
    rule.declarations.map(([property]) => property)
  )
);

/** What a property may be given: the tokens of one kind, and a few words. */
const KINDS: [properties: RegExp, token: RegExp, words: string[]][] = [
  [/^(color|background-color|border-color)$/, /^--color-/, ['transparent']],
  [/^font-family$/, /^--font-/, []],
  [/^font-size$/, /^--text-/, []],
  [/^line-height$/, /^--leading-/, []],
  [/^letter-spacing$/, /^--tracking-/, []],
  [/^(padding|margin)(-(top|right|bottom|left))?$|^(row-|column-)?gap$/, /^--space-/, ['0']],
  [/^border-radius$/, /^--radius-/, []],
  [/^box-shadow$/, /^--shadow-/, ['none']],
  [/^transition-duration$/, /^--duration-/, []],
  [/^transition-timing-function$/, /^--ease-/, []],
];

describe('the stylesheets', () => {
  it('are read', () => {
    expect(stylesheets.length).toBeGreaterThan(15);
    expect(tokens.has('--color-ground')).toBe(true);
  });

  it('take what they draw with from the design tokens', () => {
    const outside: string[] = [];
    for (const { file, selector, declarations } of written) {
      for (const [property, value] of declarations) {
        const kind = KINDS.find(([properties]) => properties.test(property));
        if (kind === undefined) continue;
        const [, token, words] = kind;
        for (const part of value.split(/\s+/)) {
          const name = /^var\((--[a-z0-9-]+)\)$/.exec(part)?.[1];
          const allowed =
            name !== undefined ? token.test(name) && tokens.has(name) : words.includes(part);
          if (!allowed) outside.push(`${file} ${selector} { ${property}: ${value} }`);
        }
      }
    }
    expect(outside).toEqual([]);
  });

  it('write no colour of their own', () => {
    const colours = written.flatMap(({ file, selector, declarations }) =>
      declarations
        .filter(([, value]) => /#[0-9a-f]{3,8}\b|\brgba?\(|\bhsla?\(/i.test(value))
        .map(([property, value]) => `${file} ${selector} { ${property}: ${value} }`)
    );
    expect(colours).toEqual([]);
  });

  it('name only tokens that exist', () => {
    const unknown = written.flatMap(({ file, selector, declarations }) =>
      declarations.flatMap(([property, value]) =>
        [...value.matchAll(/var\((--[a-z0-9-]+)\)/g)]
          .filter(([, name]) => !tokens.has(name!))
          .map(([, name]) => `${file} ${selector} { ${property}: ${name} }`)
      )
    );
    expect(unknown).toEqual([]);
  });

  // Lynx takes one file a weight: a heavier text names the heavier font.
  // A `font-weight` on top of it is drawn as a synthetic bold on Android.
  it('make a text heavier by its font, never by a weight', () => {
    const weights = written
      .filter(({ declarations }) => declarations.some(([property]) => property === 'font-weight'))
      .map(({ file, selector }) => `${file} ${selector}`);
    expect(weights).toEqual([]);
  });

  // A font a stylesheet declares is inlined in every bundle that takes the
  // stylesheet, and drawn late: the shells ship the files once, and give
  // them to Lynx under the names of the tokens before a page is shown.
  it('declare no font', () => {
    const declared = files(SRC, /\.css$/)
      .filter((path) => /@font-face|\.(ttf|otf|woff2?)\b/.test(readFileSync(path, 'utf8')))
      .map((path) => relative(SRC, path));
    expect(declared).toEqual([]);
  });

  // Lynx hands no font down from a parent: a text that sets its size and
  // names no font would be drawn in the font of the system.
  it('name the font and the line of every text they size', () => {
    const bare = written
      .filter(({ selector, declarations }) => {
        const has = (property: string) => declarations.some(([name]) => name === property);
        // A variant of a text (`--rung`) changes what its base rule set, and
        // the host draws the text of an `<input>` itself.
        const variant = selector.includes('--') || selector === '.field__input';
        return has('font-size') && !variant && !(has('font-family') && has('line-height'));
      })
      .map(({ file, selector }) => `${file} ${selector}`);
    expect(bare).toEqual([]);
  });
});

describe('the screens', () => {
  const sources = files(SRC, /\.tsx?$/).filter(
    (path) => !/\.test\.tsx?$/.test(path) && relative(SRC, path) !== 'lib/tokens.ts'
  );

  it('write no colour of their own', () => {
    const colours = sources
      .filter((path) => /['"`]#[0-9a-f]{3,8}['"`]|\brgba?\(/i.test(readFileSync(path, 'utf8')))
      .map((path) => relative(SRC, path));
    expect(colours).toEqual([]);
  });

  it('give every text a class, so that it names its font', () => {
    const bare = sources.flatMap((path) =>
      [...readFileSync(path, 'utf8').matchAll(/<text\b[^>]*>/g)]
        .filter(([tag]) => !/className=/.test(tag))
        .map(([tag]) => `${relative(SRC, path)}: ${tag.replace(/\s+/g, ' ')}`)
    );
    expect(bare).toEqual([]);
  });
});
