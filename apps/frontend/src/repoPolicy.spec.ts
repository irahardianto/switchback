/// <reference types="node" />

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { Linter, RuleTester } from 'eslint';
import type { Linter as LinterNamespace, Rule } from 'eslint';
import { describe, expect, it } from 'vitest';

const CURRENT_DIR = dirname(fileURLToPath(import.meta.url));
const FRONTEND_ROOT = resolve(CURRENT_DIR, '..');
const REPO_ROOT = resolve(FRONTEND_ROOT, '..', '..');

interface EslintConfigExports {
  readonly default: readonly LinterNamespace.Config[];
  readonly MAX_CONTROL_FLOW_DEPTH_SELECTOR: string;
  readonly maxBooleanOperatorsRule: Rule.RuleModule;
  readonly maxCognitiveComplexityRule: Rule.RuleModule;
  readonly maxFileComplexityRule: Rule.RuleModule;
  readonly maxReturnStatementsRule: Rule.RuleModule;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

function isRuleModule(value: unknown): value is Rule.RuleModule {
  return isRecord(value) && typeof value.create === 'function';
}

function isConfigArray(value: unknown): value is readonly LinterNamespace.Config[] {
  return Array.isArray(value) && value.every((entry) => isRecord(entry));
}

async function loadEslintConfigExports(): Promise<EslintConfigExports> {
  const configUrl = pathToFileURL(join(FRONTEND_ROOT, 'eslint.config.js')).href;
  const loaded: unknown = await import(/* @vite-ignore */ configUrl);
  if (!isRecord(loaded)) {
    throw new Error('Expected eslint.config.js to export an object namespace');
  }
  const {
    default: defaultExport,
    MAX_CONTROL_FLOW_DEPTH_SELECTOR,
    maxBooleanOperatorsRule,
    maxCognitiveComplexityRule,
    maxFileComplexityRule,
    maxReturnStatementsRule,
  } = loaded;

  if (
    !isConfigArray(defaultExport) ||
    typeof MAX_CONTROL_FLOW_DEPTH_SELECTOR !== 'string' ||
    !isRuleModule(maxBooleanOperatorsRule) ||
    !isRuleModule(maxCognitiveComplexityRule) ||
    !isRuleModule(maxFileComplexityRule) ||
    !isRuleModule(maxReturnStatementsRule)
  ) {
    throw new Error('eslint.config.js did not export the expected custom rules and config array');
  }

  return {
    default: defaultExport,
    MAX_CONTROL_FLOW_DEPTH_SELECTOR,
    maxBooleanOperatorsRule,
    maxCognitiveComplexityRule,
    maxFileComplexityRule,
    maxReturnStatementsRule,
  };
}

function readRepoFile(...segments: string[]): string {
  return readFileSync(join(REPO_ROOT, ...segments), 'utf8');
}

function extractTomlSection(content: string, sectionHeader: string): string {
  const lines = content.split(/\r?\n/);
  const sectionLines: string[] = [];
  let inSection = false;
  for (const line of lines) {
    const trimmed = line.trim();
    if (trimmed.startsWith('[') && trimmed.endsWith(']')) {
      if (trimmed === `[${sectionHeader}]`) {
        inSection = true;
        continue;
      }
      if (inSection) {
        break;
      }
    }
    if (inSection) {
      sectionLines.push(line);
    }
  }
  return sectionLines.join('\n');
}

function parseIntegerKey(section: string, key: string): number {
  const escaped = key.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = new RegExp(`^\\s*${escaped}\\s*=\\s*(\\d+)\\b`, 'm').exec(section);
  if (!match?.[1]) {
    throw new Error(`Expected integer key "${key}" in TOML section`);
  }
  return Number.parseInt(match[1], 10);
}

function parseBooleanKey(section: string, key: string): boolean {
  const escaped = key.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = new RegExp(`^\\s*${escaped}\\s*=\\s*(true|false)\\b`, 'm').exec(section);
  if (!match?.[1]) {
    throw new Error(`Expected boolean key "${key}" in TOML section`);
  }
  return match[1] === 'true';
}

function findRuleEntry(
  configs: readonly LinterNamespace.Config[],
  ruleName: string,
): LinterNamespace.RuleEntry {
  for (let idx = configs.length - 1; idx >= 0; idx -= 1) {
    const config = configs[idx];
    const entry = config?.rules?.[ruleName];
    if (entry !== undefined && entry !== 'off') {
      return entry;
    }
  }
  throw new Error(`Expected active ESLint rule "${ruleName}" in eslint.config.js`);
}

function extractMaxOption(entry: LinterNamespace.RuleEntry): number {
  if (!Array.isArray(entry) || entry.length < 2) {
    throw new Error('Expected tuple ESLint rule config with options');
  }
  const second: unknown = entry[1];
  if (typeof second === 'number') {
    return second;
  }
  if (isRecord(second) && typeof second.max === 'number') {
    return second.max;
  }
  throw new Error('Expected numeric limit or { max: number } in ESLint rule config');
}

const eslintExports = await loadEslintConfigExports();

const ruleTester = new RuleTester({
  languageOptions: {
    ecmaVersion: 2023,
    sourceType: 'module',
  },
});

describe('custom ESLint structural rules', () => {
  ruleTester.run('switchback/max-cognitive-complexity', eslintExports.maxCognitiveComplexityRule, {
    valid: [
      {
        name: 'flat helper within cognitive complexity limit (<= 15)',
        code: `
          function classifyScore(score) {
            if (score >= 90) return 'a';
            else if (score >= 80) return 'b';
            else if (score >= 70) return 'c';
            else return 'd';
          }
        `,
      },
      {
        name: 'Pinia defineStore container isolates independent inner actions',
        code: `
          export const useExampleStore = defineStore('example', () => {
            function firstAction(items) {
              let count = 0;
              for (const item of items) {
                if (item > 0) {
                  count += 1;
                }
              }
              return count;
            }
            function secondAction(items) {
              let count = 0;
              for (const item of items) {
                if (item < 0) {
                  count += 1;
                }
              }
              return count;
            }
            return { firstAction, secondAction };
          });
        `,
        options: [{ max: 5 }],
      },
    ],
    invalid: [
      {
        name: 'deeply nested branches exceed cognitive complexity threshold',
        code: `
          function overlyNested(a, b, c, d, e) {
            if (a) {
              for (const x of b) {
                if (x && c) {
                  while (d) {
                    if (e) {
                      break;
                    }
                  }
                }
              }
            }
          }
        `,
        errors: [{ messageId: 'tooComplex' }],
      },
      {
        name: 'Pinia defineStore still enforces limit on each individual action',
        code: `
          export const useComplexStore = defineStore('complex', () => {
            function complexAction(items, flag) {
              for (const item of items) {
                if (item > 0) {
                  if (flag) {
                    if (item > 10) {
                      continue;
                    }
                  }
                }
              }
            }
            return { complexAction };
          });
        `,
        options: [{ max: 5 }],
        errors: [{ messageId: 'tooComplex' }],
      },
      {
        name: 'recursion and compound assignments count toward cognitive complexity',
        code: `
          function recurse(n) {
            let acc = 0;
            if (n <= 0) {
              return acc;
            }
            acc += recurse(n - 1);
            return acc;
          }
        `,
        options: [{ max: 2 }],
        errors: [{ messageId: 'tooComplex' }],
      },
    ],
  });

  ruleTester.run('switchback/max-file-complexity', eslintExports.maxFileComplexityRule, {
    valid: [
      {
        name: 'aggregate complexity within file cap',
        code: `
          function first(a) {
            if (a) return 1;
            return 0;
          }
          function second(b) {
            if (b) return 2;
            return 0;
          }
        `,
        options: [{ max: 4 }],
      },
      {
        name: 'nullish coalescing does not count toward Qlty-aligned file complexity',
        code: `
          function defaults(a, b, c, d, e) {
            return a ?? b ?? c ?? d ?? e ?? 0;
          }
        `,
        options: [{ max: 1 }],
      },
    ],
    invalid: [
      {
        name: 'aggregate complexity across multiple functions exceeds file cap',
        code: `
          function first(items) {
            for (const x of items) {
              if (x > 0) {
                return x;
              }
            }
            return 0;
          }
          function second(items) {
            for (const x of items) {
              if (x < 0) {
                return x;
              }
            }
            return 0;
          }
        `,
        options: [{ max: 5 }],
        errors: [{ messageId: 'tooComplex' }],
      },
      {
        name: 'Pinia defineStore actions still aggregate toward total file complexity',
        code: `
          export const useAggregatedStore = defineStore('agg', () => {
            function alpha(items) {
              for (const x of items) {
                if (x > 0) return x;
              }
              return 0;
            }
            function beta(items) {
              for (const x of items) {
                if (x < 0) return x;
              }
              return 0;
            }
            return { alpha, beta };
          });
        `,
        options: [{ max: 5 }],
        errors: [{ messageId: 'tooComplex' }],
      },
    ],
  });

  ruleTester.run('switchback/max-boolean-operators', eslintExports.maxBooleanOperatorsRule, {
    valid: [
      {
        name: 'allows up to 3 boolean operators (&& / ||)',
        code: 'const ok = a && b && c && d;',
      },
      {
        name: 'ignores nullish coalescing chains',
        code: 'const value = a ?? b ?? c ?? d ?? e;',
      },
    ],
    invalid: [
      {
        name: 'flags 4 chained && operators',
        code: 'const ok = a && b && c && d && e;',
        errors: [{ messageId: 'tooComplex' }],
      },
      {
        name: 'flags 4 mixed && and || operators',
        code: 'const ok = (a && b) || (c && d) || e;',
        errors: [{ messageId: 'tooComplex' }],
      },
    ],
  });

  ruleTester.run('switchback/max-return-statements', eslintExports.maxReturnStatementsRule, {
    valid: [
      {
        name: 'allows up to 5 return statements in a function',
        code: `
          function label(x) {
            if (x === 1) return 'one';
            if (x === 2) return 'two';
            if (x === 3) return 'three';
            if (x === 4) return 'four';
            return 'other';
          }
        `,
      },
      {
        name: 'Pinia defineStore container counts returns per inner action independently',
        code: `
          export const useReturnsStore = defineStore('returns', () => {
            function a(x) {
              if (x === 1) return 1;
              if (x === 2) return 2;
              if (x === 3) return 3;
              return 0;
            }
            function b(x) {
              if (x === 1) return 1;
              if (x === 2) return 2;
              if (x === 3) return 3;
              return 0;
            }
            return { a, b };
          });
        `,
      },
    ],
    invalid: [
      {
        name: 'flags 6 direct return statements in a single function',
        code: `
          function tooManyReturns(x) {
            if (x === 1) return 'one';
            if (x === 2) return 'two';
            if (x === 3) return 'three';
            if (x === 4) return 'four';
            if (x === 5) return 'five';
            return 'other';
          }
        `,
        errors: [{ messageId: 'tooMany' }],
      },
      {
        name: 'flags outer function when nested callback returns push total past 5',
        code: `
          function withCallback(items, flag) {
            if (!flag) return [];
            if (items.length === 0) return [];
            return items.map((item) => {
              if (item === 1) return 'a';
              if (item === 2) return 'b';
              return 'c';
            });
          }
        `,
        errors: [{ messageId: 'tooMany' }],
      },
      {
        name: 'flags individual Pinia defineStore action exceeding 5 returns',
        code: `
          export const useTooManyStore = defineStore('tooMany', () => {
            function badAction(x) {
              if (x === 1) return 1;
              if (x === 2) return 2;
              if (x === 3) return 3;
              if (x === 4) return 4;
              if (x === 5) return 5;
              return 0;
            }
            return { badAction };
          });
        `,
        errors: [{ messageId: 'tooMany' }],
      },
    ],
  });

  describe('MAX_CONTROL_FLOW_DEPTH_SELECTOR via ESLint Linter', () => {
    const linter = new Linter({ configType: 'flat' });
    const selectorConfig: LinterNamespace.Config[] = [
      {
        languageOptions: { ecmaVersion: 2023, sourceType: 'module' },
        rules: {
          'no-restricted-syntax': [
            'error',
            {
              selector: eslintExports.MAX_CONTROL_FLOW_DEPTH_SELECTOR,
              message: 'Control flow nested too deeply (level >= 5).',
            },
          ],
        },
      },
    ];

    it('allows 4 levels of nested control flow and long else-if chains', () => {
      const code = `
        function okDepth(a, b, c, d) {
          if (a) {
            for (const x of b) {
              while (c) {
                if (d === 1) {
                  return x;
                } else if (d === 2) {
                  return x + 1;
                } else if (d === 3) {
                  return x + 2;
                } else if (d === 4) {
                  return x + 3;
                } else if (d === 5) {
                  return x + 4;
                }
              }
            }
          }
          return 0;
        }
      `;
      const messages = linter.verify(code, selectorConfig);
      expect(messages).toHaveLength(0);
    });

    it('rejects 5 levels of nested control flow including nested ternary expressions', () => {
      const nestedBlocks = `
        function tooDeep(a, b, c, d, e) {
          if (a) {
            for (const x of b) {
              while (c) {
                try {
                  if (d && e) {
                    return x;
                  }
                } catch {
                  return 0;
                }
              }
            }
          }
          return 0;
        }
      `;
      const nestedTernary = `
        function deepTernary(a, b, c, d, e) {
          if (a) {
            for (const x of b) {
              while (c) {
                if (d) {
                  return e ? x : 0;
                }
              }
            }
          }
          return 0;
        }
      `;

      const blockMessages = linter.verify(nestedBlocks, selectorConfig);
      expect(blockMessages.length).toBeGreaterThan(0);
      expect(blockMessages[0]?.ruleId).toBe('no-restricted-syntax');

      const ternaryMessages = linter.verify(nestedTernary, selectorConfig);
      expect(ternaryMessages.length).toBeGreaterThan(0);
      expect(ternaryMessages[0]?.ruleId).toBe('no-restricted-syntax');
    });
  });
});

describe('cross-tool quality threshold alignment and governance policy', () => {
  it('pins Rust workspace lints in apps/backend/Cargo.toml and inheritance in every crate', () => {
    const workspaceToml = readRepoFile('apps', 'backend', 'Cargo.toml');
    const rustLints = extractTomlSection(workspaceToml, 'workspace.lints.rust');
    const clippyLints = extractTomlSection(workspaceToml, 'workspace.lints.clippy');

    expect(rustLints).toMatch(/^\s*unsafe_code\s*=\s*"deny"/m);
    expect(clippyLints).toMatch(/^\s*unwrap_used\s*=\s*"deny"/m);
    expect(clippyLints).toMatch(/^\s*expect_used\s*=\s*"deny"/m);

    const requiredDenyLints = [
      'too_many_lines',
      'too_many_arguments',
      'cognitive_complexity',
      'type_complexity',
      'struct_excessive_bools',
      'large_enum_variant',
      'dbg_macro',
      'todo',
      'unimplemented',
      'print_stdout',
      'exit',
    ];
    for (const lint of requiredDenyLints) {
      expect(clippyLints).toMatch(
        new RegExp(
          `^\\s*${lint}\\s*=\\s*\\{\\s*level\\s*=\\s*"deny",\\s*priority\\s*=\\s*1\\s*\\}`,
          'm',
        ),
      );
    }

    const cratesDir = join(REPO_ROOT, 'apps', 'backend', 'crates');
    const crateDirs = readdirSync(cratesDir).filter((entry) =>
      statSync(join(cratesDir, entry)).isDirectory(),
    );
    expect(crateDirs.length).toBeGreaterThanOrEqual(5);

    for (const crateName of crateDirs) {
      const crateToml = readRepoFile('apps', 'backend', 'crates', crateName, 'Cargo.toml');
      const lintsSection = extractTomlSection(crateToml, 'lints');
      expect(lintsSection, `Crate ${crateName} must inherit workspace lints`).toMatch(
        /^\s*workspace\s*=\s*true\b/m,
      );
    }
  });

  it('aligns Clippy, Qlty, and ESLint structural thresholds across all three tools', () => {
    const clippyToml = readRepoFile('apps', 'backend', 'clippy.toml');
    const clippyCognitive = parseIntegerKey(clippyToml, 'cognitive-complexity-threshold');
    const clippyArgs = parseIntegerKey(clippyToml, 'too-many-arguments-threshold');
    const clippyLines = parseIntegerKey(clippyToml, 'too-many-lines-threshold');

    expect(clippyCognitive).toBe(15);
    expect(clippyArgs).toBe(5);
    expect(clippyLines).toBe(100);

    const qltyToml = readRepoFile('.qlty', 'qlty.toml');
    const qltyFileComplexitySection = extractTomlSection(qltyToml, 'smells.file_complexity');
    const qltyNestedFlowSection = extractTomlSection(qltyToml, 'smells.nested_control_flow');
    const qltyFnComplexitySection = extractTomlSection(qltyToml, 'smells.function_complexity');
    const qltyBooleanSection = extractTomlSection(qltyToml, 'smells.boolean_logic');
    const qltyParamsSection = extractTomlSection(qltyToml, 'smells.function_parameters');
    const qltyReturnsSection = extractTomlSection(qltyToml, 'smells.return_statements');

    for (const section of [
      qltyFileComplexitySection,
      qltyNestedFlowSection,
      qltyFnComplexitySection,
      qltyBooleanSection,
      qltyParamsSection,
      qltyReturnsSection,
    ]) {
      expect(parseBooleanKey(section, 'enabled')).toBe(true);
    }

    const qltyFileComplexity = parseIntegerKey(qltyFileComplexitySection, 'threshold');
    const qltyNestedFlow = parseIntegerKey(qltyNestedFlowSection, 'threshold');
    const qltyFnComplexity = parseIntegerKey(qltyFnComplexitySection, 'threshold');
    const qltyBoolean = parseIntegerKey(qltyBooleanSection, 'threshold');
    const qltyParams = parseIntegerKey(qltyParamsSection, 'threshold');
    const qltyReturns = parseIntegerKey(qltyReturnsSection, 'threshold');

    expect(qltyFileComplexity).toBe(100);
    expect(qltyNestedFlow).toBe(5);
    expect(qltyFnComplexity).toBe(16);
    expect(qltyBoolean).toBe(4);
    expect(qltyParams).toBe(6);
    expect(qltyReturns).toBe(6);

    const configs = eslintExports.default;
    const eslintMaxLines = extractMaxOption(findRuleEntry(configs, 'max-lines-per-function'));
    const eslintMaxParams = extractMaxOption(
      findRuleEntry(configs, '@typescript-eslint/max-params'),
    );
    const eslintComplexity = extractMaxOption(findRuleEntry(configs, 'complexity'));
    const eslintMaxDepth = extractMaxOption(findRuleEntry(configs, 'max-depth'));
    const eslintCognitive = extractMaxOption(
      findRuleEntry(configs, 'switchback/max-cognitive-complexity'),
    );
    const eslintFileComplexity = extractMaxOption(
      findRuleEntry(configs, 'switchback/max-file-complexity'),
    );
    const eslintBooleanOps = extractMaxOption(
      findRuleEntry(configs, 'switchback/max-boolean-operators'),
    );
    const eslintReturnStmts = extractMaxOption(
      findRuleEntry(configs, 'switchback/max-return-statements'),
    );

    expect(eslintMaxLines).toBe(100);
    expect(eslintMaxParams).toBe(5);
    expect(eslintComplexity).toBe(15);
    expect(eslintMaxDepth).toBe(4);
    expect(eslintCognitive).toBe(15);
    expect(eslintFileComplexity).toBe(99);
    expect(eslintBooleanOps).toBe(3);
    expect(eslintReturnStmts).toBe(5);

    // Cross-tool invariant: Qlty reports `>= threshold`, while Clippy and ESLint allow `<= max`.
    expect(qltyFnComplexity).toBe(clippyCognitive + 1);
    expect(qltyFnComplexity).toBe(eslintCognitive + 1);
    expect(qltyParams).toBe(clippyArgs + 1);
    expect(qltyParams).toBe(eslintMaxParams + 1);
    expect(qltyFileComplexity).toBe(eslintFileComplexity + 1);
    expect(qltyNestedFlow).toBe(eslintMaxDepth + 1);
    expect(qltyBoolean).toBe(eslintBooleanOps + 1);
    expect(qltyReturns).toBe(eslintReturnStmts + 1);
    expect(clippyLines).toBe(eslintMaxLines);
  });

  it('wires structural-guard.sh and Qlty smells enforcement into lefthook.yml and CI', () => {
    const guardScript = readRepoFile('scripts', 'structural-guard.sh');
    const lefthookYml = readRepoFile('lefthook.yml');
    const ciYml = readRepoFile('.github', 'workflows', 'ci.yml');
    const gitWorkflowRule = readRepoFile('.agents', 'rules', 'git-workflow-principles.md');

    expect(guardScript).toContain('set -euo pipefail');
    expect(guardScript).toContain('--ci');
    expect(guardScript).toContain('git diff --cached');
    expect(guardScript).toContain('git ls-files');
    for (const token of [
      'too_many_lines',
      'too_many_arguments',
      'cognitive_complexity',
      'type_complexity',
      'struct_excessive_bools',
      'large_enum_variant',
      'unsafe_code',
      'switchback\\/',
      '@ts-(ignore|nocheck)',
    ]) {
      expect(guardScript).toContain(token);
    }

    expect(lefthookYml).toContain('scripts/structural-guard.sh');
    expect(lefthookYml).toContain('apps/backend/**/*.{rs,toml}');
    expect(lefthookYml).toContain('pnpm run type-check');
    expect(lefthookYml).toContain('qlty check --no-fix --no-upgrade-check');
    expect(lefthookYml).toContain('qlty smells --quiet --no-snippets --no-upgrade-check');

    expect(ciYml).toContain('bash scripts/structural-guard.sh --ci');
    expect(ciYml).toContain('qlty check --all --no-fix --no-upgrade-check');
    expect(ciYml).toContain('qlty smells --all --quiet --no-snippets --no-upgrade-check');

    expect(gitWorkflowRule).toContain('--no-verify');
  });

  it('ignores local coverage artifacts in .gitignore and exposes frontend test:coverage script', () => {
    const gitignore = readRepoFile('.gitignore');
    expect(gitignore).toMatch(/^lcov\.info$/m);
    expect(gitignore).toMatch(/^lcov-\*\.info$/m);
    expect(gitignore).toMatch(/^apps\/frontend\/coverage\/$/m);

    const pkgRaw: unknown = JSON.parse(readRepoFile('apps', 'frontend', 'package.json'));
    expect(isRecord(pkgRaw)).toBe(true);
    const scripts = isRecord(pkgRaw) && isRecord(pkgRaw.scripts) ? pkgRaw.scripts : undefined;
    expect(scripts?.['test:coverage']).toBe('vitest run --coverage');

    const vitestConfig = readRepoFile('apps', 'frontend', 'vitest.config.ts');
    expect(vitestConfig).toMatch(/lines:\s*90\b/);
    expect(vitestConfig).toMatch(/statements:\s*88\b/);
    expect(vitestConfig).toMatch(/functions:\s*88\b/);
    expect(vitestConfig).toMatch(/branches:\s*76\b/);
  });

  it('wires SHA-pinned Qlty OIDC coverage upload and completion in CI', () => {
    const ciYml = readRepoFile('.github', 'workflows', 'ci.yml');

    const qltyCoverageRefs = ciYml.match(/uses:\s*qltysh\/qlty-action\/coverage@[^\n]+/g) ?? [];
    expect(qltyCoverageRefs.length).toBeGreaterThanOrEqual(3);
    for (const ref of qltyCoverageRefs) {
      expect(ref).toMatch(/qltysh\/qlty-action\/coverage@[0-9a-f]{40}\s+#\s*v\d+\.\d+\.\d+/);
    }

    const idTokenGrants = ciYml.match(/^\s*id-token:\s*write\b/gm) ?? [];
    expect(idTokenGrants.length).toBeGreaterThanOrEqual(3);

    expect(ciYml).toContain('llvm-tools-preview');
    expect(ciYml).toContain('cargo-llvm-cov');
    expect(ciYml).toContain('--fail-under-lines 88');
    expect(ciYml).toContain('lcov-backend.info');
    expect(ciYml).toContain('strip-prefix: ${{ github.workspace }}');
    expect(ciYml).toContain('tag: backend');

    expect(ciYml).toContain('pnpm --dir apps/frontend test:coverage');
    expect(ciYml).toContain('apps/frontend/coverage/lcov.info');
    expect(ciYml).toContain('add-prefix: apps/frontend');
    expect(ciYml).toContain('tag: frontend');

    expect(ciYml).toContain('oidc: true');
    expect(ciYml).toContain('skip-errors: true');
    expect(ciYml).toContain('total-parts-count: 2');
    expect(ciYml).toContain('command: complete');
  });

  it('documents every RawEnvSchema VITE_* key in both root and frontend .env.example templates', () => {
    const envTs = readRepoFile('apps', 'frontend', 'src', 'lib', 'env.ts');
    const schemaMatch = /const\s+RawEnvSchema\s*=\s*z\.object\(\{([\s\S]*?)\}\);/.exec(envTs);
    expect(schemaMatch?.[1]).toBeTruthy();

    const schemaBody = schemaMatch?.[1] ?? '';
    const viteKeys = Array.from(schemaBody.matchAll(/^\s*(VITE_[A-Z0-9_]+)\s*:/gm), (m) => m[1]);
    expect(viteKeys.length).toBeGreaterThanOrEqual(8);
    expect(viteKeys).toContain('VITE_STREAM_API_BASE_URL');

    const rootEnvExample = readRepoFile('.env.example');
    const frontendEnvExample = readRepoFile('apps', 'frontend', '.env.example');

    for (const key of viteKeys) {
      expect(rootEnvExample, `Root .env.example must document ${key}`).toMatch(
        new RegExp(`^#?\\s*${key}=`, 'm'),
      );
      expect(frontendEnvExample, `apps/frontend/.env.example must document ${key}`).toMatch(
        new RegExp(`^${key}=`, 'm'),
      );
    }
  });

  it('displays Qlty Maintainability and Code Coverage badges in README.md', () => {
    const readme = readRepoFile('README.md');
    expect(readme).toContain('https://qlty.sh/gh/irahardianto/projects/switchback');
    expect(readme).toContain(
      'https://qlty.sh/gh/irahardianto/projects/switchback/maintainability.svg',
    );
    expect(readme).toContain('https://qlty.sh/gh/irahardianto/projects/switchback/coverage.svg');
  });
});
