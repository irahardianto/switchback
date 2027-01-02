import js from '@eslint/js';
import tseslint from 'typescript-eslint';
import pluginVue from 'eslint-plugin-vue';
import prettierConfig from 'eslint-config-prettier';

function unwrapTypeExpressions(node) {
  let curr = node;
  let parent = curr.parent;
  while (
    parent &&
    (parent.type === 'TSAsExpression' ||
      parent.type === 'TSTypeAssertion' ||
      parent.type === 'TSNonNullExpression' ||
      parent.type === 'TSSatisfiesExpression')
  ) {
    curr = parent;
    parent = curr.parent;
  }
  return parent;
}

function getEnclosingIdentifierName(node) {
  const parent = unwrapTypeExpressions(node);
  if (!parent) return undefined;
  if (parent.type === 'VariableDeclarator' && parent.id?.type === 'Identifier') {
    return parent.id.name;
  }
  if (parent.type === 'MethodDefinition' || parent.type === 'Property') {
    if (parent.key?.type === 'Identifier') return parent.key.name;
    if (parent.key?.type === 'PrivateIdentifier') return `#${parent.key.name}`;
    if (parent.key?.type === 'Literal') return String(parent.key.value);
  }
  if (parent.type === 'PropertyDefinition') {
    if (parent.key?.type === 'Identifier') return parent.key.name;
    if (parent.key?.type === 'PrivateIdentifier') return `#${parent.key.name}`;
  }
  if (parent.type === 'AssignmentExpression') {
    if (parent.left?.type === 'Identifier') return parent.left.name;
    if (parent.left?.type === 'MemberExpression' && parent.left.property?.type === 'Identifier') {
      return parent.left.property.name;
    }
  }
  if (parent.type === 'ExportDefaultDeclaration') {
    return '<default export>';
  }
  return undefined;
}

function getFunctionName(node) {
  if (node.id?.name) {
    return node.id.name;
  }
  const enclosingName = getEnclosingIdentifierName(node);
  if (enclosingName) {
    return enclosingName;
  }
  return '<anonymous>';
}

/**
 * Pinia `defineStore('id', () => { ... })` setup callbacks act like class bodies:
 * each inner action/getter is an independent unit of logic rather than a nested closure
 * belonging to a single algorithm.
 */
function isPiniaStoreSetupCallback(node) {
  const parent = unwrapTypeExpressions(node);
  return (
    parent?.type === 'CallExpression' &&
    parent.callee?.type === 'Identifier' &&
    parent.callee.name === 'defineStore'
  );
}

export const CONTROL_FLOW_NODE =
  ':matches(IfStatement:not(IfStatement > IfStatement.alternate), ForStatement, ForInStatement, ForOfStatement, WhileStatement, DoWhileStatement, SwitchStatement, TryStatement, ConditionalExpression)';

export const MAX_CONTROL_FLOW_DEPTH_SELECTOR = Array.from(
  { length: 5 },
  () => CONTROL_FLOW_NODE,
).join(' ');

const COGNITIVE_CONTROL_NODES = [
  'IfStatement',
  'SwitchStatement',
  'ForStatement',
  'ForInStatement',
  'ForOfStatement',
  'WhileStatement',
  'DoWhileStatement',
  'CatchClause',
  'ConditionalExpression',
];

const COGNITIVE_FUNCTION_NODES = [
  'FunctionDeclaration',
  'FunctionExpression',
  'ArrowFunctionExpression',
];

function isElseIfStatement(node) {
  const parent = node.parent;
  return parent?.type === 'IfStatement' && parent.alternate === node;
}

function hasFinalElseClause(node) {
  return (
    node.alternate !== null && node.alternate !== undefined && node.alternate.type !== 'IfStatement'
  );
}

function isBooleanOperator(node) {
  return node?.type === 'LogicalExpression' && (node.operator === '&&' || node.operator === '||');
}

function isSameOperatorSequenceMember(node) {
  const parent = node.parent;
  return parent?.type === 'LogicalExpression' && parent.operator === node.operator;
}

function definesOwnThisBinding(fnNode) {
  return (
    fnNode.type !== 'ArrowFunctionExpression' ||
    unwrapTypeExpressions(fnNode)?.type === 'PropertyDefinition'
  );
}

function isDirectRecursiveCall(callee, frame, allowThis) {
  const fnNode = frame.node;
  if (callee?.type === 'Identifier') {
    if (fnNode.id?.name === callee.name) return true;
    const parent = unwrapTypeExpressions(fnNode);
    if (parent?.type === 'VariableDeclarator' && parent.id?.type === 'Identifier') {
      return parent.id.name === callee.name;
    }
    if (parent?.type === 'AssignmentExpression' && parent.left?.type === 'Identifier') {
      return parent.left.name === callee.name;
    }
    return false;
  }
  if (
    allowThis &&
    callee?.type === 'MemberExpression' &&
    callee.object?.type === 'ThisExpression'
  ) {
    if (callee.property?.type === 'Identifier') return callee.property.name === frame.name;
    if (callee.property?.type === 'PrivateIdentifier') {
      return `#${callee.property.name}` === frame.name;
    }
  }
  return false;
}

function isRecursiveCallInFrames(callee, frames) {
  let allowThis = true;
  for (let i = frames.length - 1; i >= 0; i -= 1) {
    const frame = frames[i];
    if (frame.isFileRoot || frame.isContainer) break;
    if (isDirectRecursiveCall(callee, frame, allowThis)) return true;
    if (definesOwnThisBinding(frame.node)) {
      allowThis = false;
    }
  }
  return false;
}

function createCognitiveComplexityVisitors({
  frames,
  countNullishOperators,
  treatPiniaAsContainer,
  onRootFunctionExit,
}) {
  function currentFrame() {
    return frames[frames.length - 1];
  }

  function enterFunction(node) {
    const parent = currentFrame();
    const isContainer = treatPiniaAsContainer && isPiniaStoreSetupCallback(node);
    const parentDeepens = parent && !parent.isFileRoot && !parent.isContainer;
    frames.push({
      node,
      name: getFunctionName(node),
      score: 0,
      depth: parentDeepens ? parent.depth + 1 : (parent?.depth ?? 0),
      isFileRoot: false,
      isContainer,
    });
  }

  function exitFunction() {
    const frame = frames.pop();
    if (!frame) return;
    const parent = currentFrame();
    if (frame.isContainer) {
      if (parent) {
        parent.score += frame.score;
      }
      return;
    }
    if (parent && !parent.isContainer) {
      parent.score += frame.score;
      return;
    }
    if (parent && parent.isContainer) {
      parent.score += frame.score;
      onRootFunctionExit?.(frame);
      return;
    }
    onRootFunctionExit?.(frame);
  }

  function enterControlFlow(node) {
    const frame = currentFrame();
    if (!frame) return;
    if (isElseIfStatement(node)) {
      frame.score += hasFinalElseClause(node) ? 2 : 1;
      return;
    }
    frame.score += 1 + frame.depth;
    if (node.type === 'IfStatement' && hasFinalElseClause(node)) {
      frame.score += 1;
    }
    frame.depth += 1;
  }

  function exitControlFlow(node) {
    const frame = currentFrame();
    if (!frame || isElseIfStatement(node)) return;
    frame.depth -= 1;
  }

  function enterJump() {
    const frame = currentFrame();
    if (!frame) return;
    frame.score += 1;
  }

  const visitors = {
    'FunctionDeclaration:exit': exitFunction,
    'FunctionExpression:exit': exitFunction,
    'ArrowFunctionExpression:exit': exitFunction,
    ContinueStatement: enterJump,
    BreakStatement: enterJump,
    AssignmentExpression(node) {
      const frame = currentFrame();
      if (frame && node.operator !== '=') {
        frame.score += 1;
      }
    },
    LogicalExpression(node) {
      const frame = currentFrame();
      if (
        !frame ||
        (!countNullishOperators && !isBooleanOperator(node)) ||
        isSameOperatorSequenceMember(node)
      ) {
        return;
      }
      frame.score += 1;
    },
    CallExpression(node) {
      const frame = currentFrame();
      if (!frame || frame.isFileRoot || frame.isContainer) return;
      if (isRecursiveCallInFrames(node.callee, frames)) {
        frame.score += 1;
      }
    },
  };

  for (const type of COGNITIVE_FUNCTION_NODES) {
    visitors[type] = enterFunction;
  }

  for (const type of COGNITIVE_CONTROL_NODES) {
    visitors[type] = enterControlFlow;
    visitors[`${type}:exit`] = exitControlFlow;
  }

  return visitors;
}

/**
 * Cognitive complexity aligned with Qlty `[smells.function_complexity]` (threshold = 16 -> max: 15)
 * and Clippy `cognitive-complexity-threshold = 15`.
 */
export const maxCognitiveComplexityRule = {
  meta: {
    type: 'suggestion',
    schema: [
      {
        type: 'object',
        properties: { max: { type: 'integer', minimum: 1 } },
        additionalProperties: false,
      },
    ],
    messages: {
      tooComplex:
        "Function '{{name}}' has cognitive complexity {{count}}, above the maximum of {{max}}. Extract nested branches, loops, and inline callbacks into named helper functions.",
    },
  },
  create(context) {
    const max = context.options[0]?.max ?? 15;
    const frames = [];
    return createCognitiveComplexityVisitors({
      frames,
      countNullishOperators: true,
      treatPiniaAsContainer: true,
      onRootFunctionExit(frame) {
        if (frame.name === '<default export>') return;
        if (frame.score > max) {
          context.report({
            node: frame.node,
            messageId: 'tooComplex',
            data: {
              name: frame.name,
              count: String(frame.score),
              max: String(max),
            },
          });
        }
      },
    });
  },
};

/**
 * Return statement cap aligned with Qlty `[smells.return_statements]` (threshold = 6 -> max: 5).
 */
export const maxReturnStatementsRule = {
  meta: {
    type: 'suggestion',
    schema: [
      {
        type: 'object',
        properties: { max: { type: 'integer', minimum: 1 } },
        additionalProperties: false,
      },
    ],
    messages: {
      tooMany:
        "Function '{{name}}' has too many return statements ({{count}}). Maximum allowed is {{max}}. Extract cohesive helper functions or named handlers instead of accumulating branches or inline callbacks.",
    },
  },
  create(context) {
    const max = context.options[0]?.max ?? 5;
    const stack = [];
    function enterFunction(node) {
      stack.push({
        node,
        directReturns: 0,
        totalReturns: 0,
        isContainer: isPiniaStoreSetupCallback(node),
      });
    }
    function exitFunction(node) {
      const current = stack.pop();
      if (!current || current.isContainer) return;
      const parent = stack[stack.length - 1];
      if (parent && !parent.isContainer) {
        parent.totalReturns += current.totalReturns;
        if (current.directReturns > max) {
          context.report({
            node,
            messageId: 'tooMany',
            data: {
              name: getFunctionName(node),
              count: String(current.directReturns),
              max: String(max),
            },
          });
        }
      } else if (current.totalReturns > max) {
        context.report({
          node,
          messageId: 'tooMany',
          data: {
            name: getFunctionName(node),
            count: String(current.totalReturns),
            max: String(max),
          },
        });
      }
    }
    return {
      FunctionDeclaration: enterFunction,
      FunctionExpression: enterFunction,
      ArrowFunctionExpression: enterFunction,
      'FunctionDeclaration:exit': exitFunction,
      'FunctionExpression:exit': exitFunction,
      'ArrowFunctionExpression:exit': exitFunction,
      ReturnStatement() {
        const top = stack[stack.length - 1];
        if (top && !top.isContainer) {
          top.directReturns += 1;
          top.totalReturns += 1;
        }
      },
    };
  },
};

function countBooleanOperators(node) {
  if (!isBooleanOperator(node)) return 0;
  return 1 + countBooleanOperators(node.left) + countBooleanOperators(node.right);
}

/**
 * Boolean operator cap aligned with Qlty `[smells.boolean_logic]` (threshold = 4 -> max: 3).
 */
export const maxBooleanOperatorsRule = {
  meta: {
    type: 'suggestion',
    schema: [
      {
        type: 'object',
        properties: { max: { type: 'integer', minimum: 1 } },
        additionalProperties: false,
      },
    ],
    messages: {
      tooComplex:
        'Boolean expression has {{count}} logical operators (&& / ||), above the maximum of {{max}}. Extract a named predicate or lookup table instead of a long inline chain.',
    },
  },
  create(context) {
    const max = context.options[0]?.max ?? 3;
    return {
      LogicalExpression(node) {
        if (!isBooleanOperator(node)) return;
        if (isBooleanOperator(node.parent)) return;
        const count = countBooleanOperators(node);
        if (count > max) {
          context.report({
            node,
            messageId: 'tooComplex',
            data: { count: String(count), max: String(max) },
          });
        }
      },
    };
  },
};

/**
 * Aggregate per-file cognitive complexity cap aligned with Qlty `[smells.file_complexity]`
 * (threshold = 100 -> max: 99).
 */
export const maxFileComplexityRule = {
  meta: {
    type: 'suggestion',
    schema: [
      {
        type: 'object',
        properties: { max: { type: 'integer', minimum: 1 } },
        additionalProperties: false,
      },
    ],
    messages: {
      tooComplex:
        'File has aggregate cognitive complexity {{count}}, above the maximum of {{max}} (matching Qlty [smells.file_complexity] threshold = 100). Extract cohesive helper modules instead of growing a multi-concern file.',
    },
  },
  create(context) {
    const max = context.options[0]?.max ?? 99;
    const frames = [];
    const visitors = createCognitiveComplexityVisitors({
      frames,
      countNullishOperators: false,
      treatPiniaAsContainer: false,
    });
    visitors.Program = (node) => {
      frames.push({
        node,
        name: '<file>',
        score: 0,
        depth: 0,
        isFileRoot: true,
        isContainer: false,
      });
    };
    visitors['Program:exit'] = (node) => {
      const root = frames.pop();
      if (!root || root.score <= max) return;
      context.report({
        node,
        messageId: 'tooComplex',
        data: {
          count: String(root.score),
          max: String(max),
        },
      });
    };
    return visitors;
  },
};

const switchbackPlugin = {
  rules: {
    'max-return-statements': maxReturnStatementsRule,
    'max-cognitive-complexity': maxCognitiveComplexityRule,
    'max-file-complexity': maxFileComplexityRule,
    'max-boolean-operators': maxBooleanOperatorsRule,
  },
};

export default tseslint.config(
  {
    ignores: ['dist/**', 'node_modules/**', 'coverage/**', '*.d.ts'],
  },
  js.configs.recommended,
  ...tseslint.configs.strictTypeChecked,
  ...pluginVue.configs['flat/recommended'],
  {
    languageOptions: {
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
        extraFileExtensions: ['.vue'],
      },
    },
    rules: {
      '@typescript-eslint/no-explicit-any': 'error',
      '@typescript-eslint/no-floating-promises': 'error',
      '@typescript-eslint/no-misused-promises': 'error',
      '@typescript-eslint/await-thenable': 'error',
      '@typescript-eslint/only-throw-error': 'error',
      '@typescript-eslint/prefer-promise-reject-errors': ['error', { allowThrowingUnknown: true }],
      '@typescript-eslint/switch-exhaustiveness-check': 'error',
      '@typescript-eslint/no-unnecessary-type-assertion': 'error',
      '@typescript-eslint/no-unsafe-assignment': 'error',
      '@typescript-eslint/no-empty-function': 'error',
      '@typescript-eslint/max-params': ['error', { max: 5 }],
      '@typescript-eslint/consistent-type-imports': [
        'error',
        { prefer: 'type-imports', fixStyle: 'separate-type-imports' },
      ],
      '@typescript-eslint/no-unused-vars': [
        'error',
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_' },
      ],
      '@typescript-eslint/restrict-template-expressions': [
        'error',
        { allowNumber: true, allowBoolean: true },
      ],
      'no-empty': ['error', { allowEmptyCatch: false }],
      eqeqeq: ['error', 'always'],
      'no-var': 'error',
      'prefer-const': 'error',
      'vue/multi-word-component-names': 'error',
      'vue/no-v-html': 'error',
      'vue/no-use-v-if-with-v-for': 'error',
      'vue/define-macros-order': [
        'error',
        { order: ['defineOptions', 'defineProps', 'defineEmits', 'defineModel', 'defineSlots'] },
      ],
      'vue/component-api-style': ['error', ['script-setup']],
      'vue/block-lang': ['error', { script: { lang: 'ts' } }],
      'vue/no-unused-refs': 'error',
      'vue/no-useless-v-bind': 'error',
      'vue/no-empty-component-block': 'error',
      'vue/no-duplicate-attr-inheritance': 'error',
      'vue/prefer-true-attribute-shorthand': 'error',
      'vue/no-v-text-v-html-on-component': 'error',
    },
  },
  {
    files: ['src/**/*.ts', 'src/**/*.tsx', 'src/**/*.vue'],
    ignores: ['src/**/*.spec.ts', 'src/**/*.test.ts'],
    plugins: {
      switchback: switchbackPlugin,
    },
    rules: {
      'no-console': ['error', { allow: ['error'] }],
      'max-depth': ['error', 4],
      'no-restricted-syntax': [
        'error',
        {
          selector: MAX_CONTROL_FLOW_DEPTH_SELECTOR,
          message:
            'Control flow is nested too deeply (level >= 5). Decompose into focused helper functions or flatten branches with early returns.',
        },
      ],
      'max-lines-per-function': ['error', { max: 100, skipBlankLines: true, skipComments: true }],
      complexity: ['error', { max: 15 }],
      'switchback/max-return-statements': ['error', { max: 5 }],
      'switchback/max-cognitive-complexity': ['error', { max: 15 }],
      'switchback/max-file-complexity': ['error', { max: 99 }],
      'switchback/max-boolean-operators': ['error', { max: 3 }],
    },
  },
  {
    files: ['**/*.vue'],
    languageOptions: {
      parserOptions: {
        parser: tseslint.parser,
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
        extraFileExtensions: ['.vue'],
      },
    },
    rules: {
      'no-undef': 'off',
    },
  },
  {
    files: ['src/**/*.spec.ts', 'src/**/*.test.ts'],
    rules: {
      'no-console': 'off',
      '@typescript-eslint/no-empty-function': 'off',
      '@typescript-eslint/max-params': 'off',
    },
  },
  {
    files: ['**/*.js', '**/*.mjs', '**/*.cjs'],
    ...tseslint.configs.disableTypeChecked,
    rules: {
      ...tseslint.configs.disableTypeChecked.rules,
      'no-undef': 'off',
    },
  },
  prettierConfig,
);
