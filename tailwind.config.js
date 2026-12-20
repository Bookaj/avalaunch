/** @type {import('tailwindcss').Config} */
export default {
  darkMode: "class",
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      fontFamily: {
        sans: [
          '"Segoe UI"',
          "Inter",
          "system-ui",
          "-apple-system",
          "sans-serif",
        ],
        mono: [
          '"Cascadia Code"',
          '"JetBrains Mono"',
          "Consolas",
          "monospace",
        ],
      },
      colors: {
        accent: {
          DEFAULT: "#0067c0",
          hover: "#005a9e",
          light: "#eff6fc",
          dark: "#1a3a5c",
        },
      },
    },
  },
  plugins: [],
};
