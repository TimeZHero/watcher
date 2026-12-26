import '../css/app.css';
import { createInertiaApp } from '@inertiajs/react';
import { applyChosenTheme } from './theme';

applyChosenTheme();

// The progress bar injects a <style> element, which the Content-Security-Policy forbids
void createInertiaApp({ progress: false });
