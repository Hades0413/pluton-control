import css from '@eslint/css';
import js from '@eslint/js';
import reactHooks from 'eslint-plugin-react-hooks';
import { defineConfig, globalIgnores } from 'eslint/config';
import globals from 'globals';
import tseslint from 'typescript-eslint';
import { tokensOnly } from './eslint-tokens.js';

export default defineConfig([
  globalIgnores(['dist', 'src/bindings']),
  {
    files: ['**/*.js'],
    extends: [js.configs.recommended],
    languageOptions: { globals: globals.node },
  },
  {
    files: ['**/*.{ts,tsx}'],
    extends: [
      js.configs.recommended,
      tseslint.configs.recommendedTypeChecked,
      reactHooks.configs.flat.recommended,
    ],
    languageOptions: {
      globals: globals.browser,
      parserOptions: { projectService: true, tsconfigRootDir: import.meta.dirname },
    },
    rules: {
      '@typescript-eslint/no-explicit-any': 'error',
      'react-hooks/exhaustive-deps': 'error',
      'no-restricted-syntax': [
        'error',
        {
          selector: 'JSXAttribute[name.name="style"]',
          message: 'Los estilos van en CSS Modules con tokens.',
        },
        {
          selector: 'JSXAttribute[name.name="dangerouslySetInnerHTML"]',
          message: 'El contenido se pinta como texto, nunca como HTML.',
        },
        {
          selector: 'Literal[value=/^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/]',
          message: 'Los colores salen de los tokens.',
        },
        {
          selector: 'JSXText[value=/[a-zA-ZáéíóúÁÉÍÓÚñÑ]/]',
          message: 'Los textos salen de src/locales.',
        },
        {
          selector:
            'JSXAttribute[name.name=/^(alt|aria-label|placeholder|title|label)$/] > Literal',
          message: 'Los textos salen de src/locales.',
        },
      ],
    },
  },
  {
    files: ['src/**/*.css'],
    ignores: ['src/styles/tokens.css'],
    language: 'css/css',
    plugins: { css, local: { rules: { 'tokens-only': tokensOnly } } },
    rules: { 'local/tokens-only': 'error' },
  },
  {
    files: ['src/**/*.{ts,tsx}'],
    ignores: ['src/transport/**', 'src/platform/**'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          patterns: [
            {
              group: ['@tauri-apps/*'],
              message: 'Solo src/transport y src/platform hablan con Tauri.',
            },
          ],
        },
      ],
    },
  },
]);
