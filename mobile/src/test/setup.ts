import { beforeEach } from 'vitest';

import { forgetShown } from '../lib/lifecycle.js';

// A test starts as an app that was not just back in front: the first event
// that says it is says a return of its own.
beforeEach(forgetShown);
