import { constructorParametersDownlevelTransform } from "@angular/compiler-cli/private/tooling";
import ts from "typescript";
import { defineConfig, type Plugin } from "vitest/config";

/**
 * The Angular CLI's JIT transform, for the sources that mount `@orrery/chat`
 * (its own sources, the `@orrery/ui` components it draws, and the ADE's chat panel). Under raw vitest the JIT
 * compiler cannot see signal inputs, outputs and queries (NG0950); the CLI
 * runs this transform before JIT. Same plugin as
 * `harness/clients/chat-angular/vitest.config.ts`, scoped to those paths so
 * every other ADE spec runs exactly as before.
 */
function angularJit(): Plugin {
  const options: ts.CompilerOptions = {
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    experimentalDecorators: true,
    emitDecoratorMetadata: false,
    useDefineForClassFields: false,
    sourceMap: true,
    inlineSources: true,
    noResolve: true,
    isolatedModules: true,
    skipLibCheck: true,
    noLib: true,
  };
  return {
    name: "orrery-angular-jit",
    enforce: "pre",
    transform(code, id) {
      const file = id.split("?")[0]!.replaceAll("\\", "/");
      if (!/\/(chat-angular\/src|ui\/angular\/src\/lib|ade\/src\/app\/(harness-chat|deck|cloud|needs-you))\/.*\.ts$/.test(file) || !code.includes("@angular/core")) return null;
      const host = ts.createCompilerHost(options);
      const getSourceFile = host.getSourceFile.bind(host);
      host.getSourceFile = (name, lang, ...rest) =>
        name.replaceAll("\\", "/") === file ? ts.createSourceFile(name, code, lang, true) : getSourceFile(name, lang, ...rest);
      const program = ts.createProgram([file], options, host);
      let js = "";
      let map: string | undefined;
      program.emit(
        program.getSourceFile(file),
        (name, text) => {
          if (name.endsWith(".map")) map = text;
          else if (name.endsWith(".js")) js = text.replace(/\/\/# sourceMappingURL=.*$/m, "");
        },
        undefined,
        false,
        { before: [constructorParametersDownlevelTransform(program)] },
      );
      return { code: js, map: map ?? null };
    },
  };
}

export default defineConfig({
  plugins: [angularJit()],
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: ['src/test-setup.ts'],
    include: ['src/**/*.spec.ts', 'scripts/**/*.spec.ts', 'tools/**/*.spec.ts'],
    // Angular component specs render real templates in jsdom; under a full
    // parallel run the heavy modals exceed vitest's 5 s default on this box.
    testTimeout: 15_000,
  },
});
