#!/usr/bin/gjs -m

import GLib from 'gi://GLib';
import System from 'system';

import { runSuites } from './minijasmine.js';

const specPath = ARGV[0];
if (!specPath) {
    console.error('Usage: run-spec.js <spec-file>');
    System.exit(1);
}

await import(GLib.filename_to_uri(specPath, null));

print(runSuites());
