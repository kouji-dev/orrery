// A client that starts a long-lived command and never leaves (children.rs).
// The command is a grandchild of orrery, so it must die with it.
import { spawn } from 'node:child_process';

spawn('ping', ['-n', '600', '127.0.0.1'], { stdio: 'ignore' });
