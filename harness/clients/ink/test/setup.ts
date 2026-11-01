// Decision 0095: the binder is WebAssembly, loaded once before anything binds.
import { ready } from "@orrery/bind";

await ready();
