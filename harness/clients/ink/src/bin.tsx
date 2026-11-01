#!/usr/bin/env node
/** The shipped Ink client: the library with no components of your own (decision 0093). */

import { createClient } from "./index.js";

void createClient().run();
