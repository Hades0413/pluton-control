/// <reference types="vitest/config" />
import babel from '@rolldown/plugin-babel';
import react, { reactCompilerPreset } from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const debug = Boolean(process.env['TAURI_ENV_DEBUG']);

export default defineConfig({
  plugins: [react(), babel({ presets: [reactCompilerPreset()] })],
  // Por encima de la espera de las ayudas (10 s): un fallo enseña su causa y un bloqueo sigue fallando.
  test: { testTimeout: 15_000 },
  clearScreen: false,
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  server: { port: 5173, strictPort: true },
  build: {
    target: 'safari13',
    minify: !debug,
    sourcemap: debug,
  },
});
