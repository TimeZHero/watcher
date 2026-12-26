import inertia from '@inertiajs/vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'storage/**', 'target/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        // Only the pages follow this formatter; the rest keeps its own layout
        ignorePatterns: ['**/*.md', '**/*.json', '**/*.yml', '**/*.css', 'resources/views/**'],
    },
    plugins: lazyPlugins(() => [laravel({ input: 'resources/js/app.tsx', refresh: false }), inertia(), react()]),
    server: { watch: { ignored: ['**/storage/**', '**/target/**'] } },
});
