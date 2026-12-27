import { build } from 'esbuild';
import { compile } from 'svelte/compiler';
import { readFile, mkdir, writeFile } from 'node:fs/promises';

const bundle = await build({
  entryPoints: ['main.ts'],
  write: false,
  bundle: true,
  minify: true,
  target: 'chrome100',
  conditions: ['browser'],
  format: 'iife',
  legalComments: 'inline',
  plugins: [
    {
      name: 'svelte',
      setup(builder) {
        builder.onLoad({ filter: /\.svelte$/ }, async ({ path }) => {
          const result = compile(await readFile(path, 'utf8'), { filename: path, generate: 'client' });
          return { contents: result.js.code, loader: 'js' };
        });
      },
    },
  ],
});
const textures = await Promise.all(
  ['click', 'hold', 'flick', 'drag'].map(
    async (name) =>
      'data:image/png;base64,' +
      (await readFile('../../assets/skins/phigros/' + name + '.png')).toString('base64')
  )
);
const css = await readFile('theme.css', 'utf8');
const code = bundle.outputFiles[0].text.replaceAll('</script', '<\\/script');
await mkdir('dist', { recursive: true });
await writeFile(
  'dist/index.html',
  `<!doctype html>
<html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, maximum-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; font-src https://alpha.invalid; script-src 'unsafe-inline'; style-src 'unsafe-inline'">
<title>PhiStudio Alpha</title><style>${css}</style>
<body><script>window.noteSkin=${JSON.stringify(textures)};${code}</script></body></html>`
);
