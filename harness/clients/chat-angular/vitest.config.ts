import { constructorParametersDownlevelTransform } from "@angular/compiler-cli/private/tooling";
import ts from "typescript";
import { defineConfig, type Plugin } from "vitest/config";

/**
 * The Angular CLI's JIT transform, for the library's own sources and specs.
 *
 * Under raw vitest the Angular JIT compiler cannot see signal inputs, outputs
 * and queries (`input()`, `output()`, `viewChild()`): those are discovered by
 * the compiler, not by decorators (NG0950 otherwise). The CLI runs this same
 * transform before JIT; doing it here lets the specs mount the components as
 * an app would, with no stubs. kouji-ui is already compiled and needs nothing.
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
      if (!/\/(chat-angular\/(src|test)|ui\/angular\/src)\/.*\.ts$/.test(file) || !code.includes("@angular/core")) return null;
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
    environment: "jsdom",
    setupFiles: ["test/setup.ts"],
    include: ["test/**/*.spec.ts"],
    // The first test of each file pays for Angular's JIT and the component library's import. On a slow or busy
    // machine that passes 15 s: on Linux, 2 runs of 5 timed out there.
    testTimeout: 60_000,
  },
});
