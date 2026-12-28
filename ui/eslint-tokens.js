// Regla local: en los componentes, colores y medidas salen de `styles/tokens.css`.
const colour =
  /#[\da-f]{3,8}\b|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color-mix)\(|(?<![\w-])(?:aqua|black|blue|brown|crimson|cyan|fuchsia|gold|gray|green|grey|lime|magenta|maroon|navy|olive|orange|pink|purple|red|silver|teal|white|yellow)(?![\w-])/i;
const size = /(?<![\w.-])(?:\d*\.)?\d*[1-9]\d*(?:\.\d+)?(?:px|rem|em|pt|pc|cm|mm|in|ch|ex)\b/i;

/** @type {import('eslint').Rule.RuleModule} */
export const tokensOnly = {
  meta: {
    type: 'problem',
    messages: { fixed: 'Usa un token de styles/tokens.css en vez de un color o una medida fija.' },
    schema: [],
  },
  create(context) {
    return {
      Declaration(node) {
        // Los nombres de las variables (`--color-danger`) no son valores.
        const value = context.sourceCode.getText(node.value).replace(/--[\w-]+/g, '');
        if (colour.test(value) || size.test(value)) {
          context.report({ loc: node.loc, messageId: 'fixed' });
        }
      },
    };
  },
};
