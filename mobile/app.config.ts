// @ts-nocheck
import { defineConfig } from '@lynx-js/rspeedy'
import { pluginQRCode } from '@lynx-js/qrcode-rsbuild-plugin'
import { pluginReactLynx } from '@lynx-js/react-rsbuild-plugin'
import type { AppConfig } from 'sparkling-app-cli'

import { color } from './src/lib/tokens.ts'

/**
 * Where the imkitchen api answers. Every build talks to the one a developer
 * runs on their machine (`make dev`, port 3000) unless told otherwise, so a
 * stray build never reaches production:
 *   - Android emulator: http://10.0.2.2:3000 (the default)
 *   - USB device:       `adb reverse tcp:3000 tcp:3000` + http://localhost:3000
 *   - iOS simulator:    http://localhost:3000 (it shares the Mac's network)
 * Set `IMKITCHEN_API_URL` for anything else. A release build only talks
 * https: neither shell lets plain http through outside debug.
 */
const apiUrl = (process.env.IMKITCHEN_API_URL ?? 'http://10.0.2.2:3000').replace(/\/+$/, '')

/**
 * Where www answers, the public pages of imkitchen: the app shows its help
 * from there. `http://10.0.2.2:3010` by default (the www of `make www.dev`,
 * seen from the Android emulator); set `IMKITCHEN_WWW_URL` for anything
 * else.
 */
const wwwUrl = (process.env.IMKITCHEN_WWW_URL ?? 'http://10.0.2.2:3010').replace(/\/+$/, '')

/**
 * What only who builds the app uses: the component gallery, its bundle and
 * the way to it from the about screen. In while developing (`npm run dev`),
 * out of a build unless it asks (`IMKITCHEN_DEV_TOOLS=1 npm run build`).
 */
const devTools = process.env.NODE_ENV === 'development' || process.env.IMKITCHEN_DEV_TOOLS === '1'

/**
 * The version the about screen shows: the release a build for the stores is
 * made of (`IMKITCHEN_VERSION`, mobile-store.yaml), else the one of
 * package.json.
 */
const appVersion = process.env.IMKITCHEN_VERSION || process.env.npm_package_version || '0.0.0'

const lynxConfig = defineConfig({
  source: {
    entry: {
      // One bundle per native container. `main` hosts the tab bar; a pushed
      // screen gets its own bundle so it keeps the native back gesture.
      // Keep in step with `Bundle` in src/lib/nav.ts.
      main: './src/pages/main/index.tsx',
      about: './src/pages/about/index.tsx',
      recipe: './src/pages/recipe/index.tsx',
      'recipe-edit': './src/pages/recipe-edit/index.tsx',
      'recipe-import': './src/pages/recipe-import/index.tsx',
      dish: './src/pages/dish/index.tsx',
      'dish-edit': './src/pages/dish-edit/index.tsx',
      'meal-pick': './src/pages/meal-pick/index.tsx',
      cook: './src/pages/cook/index.tsx',
      ...(devTools ? { gallery: './src/pages/gallery/index.tsx' } : {}),
    },
    define: {
      __API_BASE_URL__: JSON.stringify(apiUrl),
      __WWW_URL__: JSON.stringify(wwwUrl),
      __APP_VERSION__: JSON.stringify(appVersion),
      __DEV_TOOLS__: JSON.stringify(devTools),
    },
  },
  output: {
    assetPrefix: 'asset:///',
    // The fonts of the design come with the app, once, next to the bundles:
    // each shell gives them to Lynx under the name of their file before a
    // page is shown (HostFonts), so no stylesheet declares one and no bundle
    // holds one.
    copy: [{ from: './src/assets/fonts/*.ttf', to: 'fonts/[name][ext]' }],
    // A picture stays inside the bundle that shows it (the tab icons): iOS
    // shows none that is a file next to the bundles.
    dataUriLimit: { image: 4 * 1024 },
    filename: {
      bundle: '[name].lynx.bundle',
    },
  },
  plugins: [
    pluginQRCode({
      schema(url: string): string {
        return `${url}?fullscreen=true`
      },
    }),
    pluginReactLynx(),
  ],
})

const config: AppConfig = {
  lynxConfig,
  appName: 'imkitchen',
  platform: {
    android: {
      packageName: 'app.imkitchen.android',
    },
    ios: {
      bundleIdentifier: 'app.imkitchen.ios',
    },
  },
  paths: {
    androidAssets: 'android/app/src/main/assets',
    iosAssets: 'ios/SparklingGo/SparklingGo/Resources/Assets',
  },
  appIcon: './resource/app_icon.png',
  router: {
    main: {
      path: './lynxPages/main',
    },
  },
  plugin: [
    [
      'splash-screen',
      {
        // The paper of the design tokens, light and dark.
        backgroundColor: color.light.paper,
        image: './resource/splash_icon.png',
        dark: {
          image: './resource/splash_icon.png',
          backgroundColor: color.dark.paper,
        },
        imageWidth: 160,
      },
    ],
  ],
}

export default config
