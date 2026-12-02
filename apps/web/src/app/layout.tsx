import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "Rustory — Pahami Kode Proyek Anda",
  description:
    "Platform belajar dan intelijen codebase: pahami alur kode, cari simbol, dan pelajari proyek langkah demi langkah.",
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="id">
      <head>
        <link
          href="https://api.fontshare.com/v2/css?f[]=general-sans@400,500,600&display=swap"
          rel="stylesheet"
        />
        <link
          href="https://fonts.googleapis.com/css2?family=Geist+Mono:wght@400&display=swap"
          rel="stylesheet"
        />
      </head>
      <body>{children}</body>
    </html>
  );
}
