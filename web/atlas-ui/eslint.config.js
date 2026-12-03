import js from "@eslint/js";
import jsxA11y from "eslint-plugin-jsx-a11y";
import react from "eslint-plugin-react";
import reactHooks from "eslint-plugin-react-hooks";
import tseslint from "typescript-eslint";

const browserGlobals = {
  document: "readonly",
  history: "readonly",
  localStorage: "readonly",
  performance: "readonly",
  window: "readonly",
};

export default [
  {
    ignores: [
      "src/routeTree.gen.ts",
      "dist/**",
      "node_modules/**",
      "src/generated/**",
      "vite.config.ts",
    ],
  },
  js.configs.recommended,
  {
    // Keep the additional recommended rules from @eslint/js 10 on ESLint 9.
    rules: {
      "no-unassigned-vars": "error",
      "no-useless-assignment": "error",
      "preserve-caught-error": ["error", { requireCatchParameter: false }],
    },
  },
  ...tseslint.configs.recommended,
  {
    files: ["src/**/*.{ts,tsx}"],
    languageOptions: {
      globals: browserGlobals,
      parserOptions: {
        ecmaFeatures: {
          jsx: true,
        },
      },
    },
    plugins: {
      react,
      "react-hooks": reactHooks,
      "jsx-a11y": jsxA11y,
    },
    rules: {
      ...react.configs.recommended.rules,
      ...react.configs["jsx-runtime"].rules,
      ...reactHooks.configs.recommended.rules,
      ...jsxA11y.configs.recommended.rules,
      "@typescript-eslint/no-unused-vars": [
        "error",
        {
          argsIgnorePattern: "^_",
          varsIgnorePattern: "^_",
        },
      ],
      "react/prop-types": "off",
    },
    settings: {
      react: {
        version: "detect",
      },
    },
  },
  {
    files: ["src/**/*.test.{ts,tsx}", "src/test/**/*.ts"],
    languageOptions: {
      globals: {
        ...browserGlobals,
        expect: "readonly",
        vi: "readonly",
      },
    },
  },
];
