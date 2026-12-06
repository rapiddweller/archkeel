import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// The real v6 examples and the schema live in docs/review/contract-minimal; the
// prototype reads them in place instead of copying them (one source of truth).
export default defineConfig({
  base: './',
  plugins: [react()],
  server: { fs: { allow: ['../..'] } },
});
