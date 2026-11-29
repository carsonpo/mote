import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
import Link from "next/link";
import "./conduit.css";
import { HomeLink } from "./home-link";

export const metadata: Metadata = { title: "Conduit", description: "A place to share your knowledge.", icons: { icon: "data:," } };
export const viewport: Viewport = { width: "device-width", initialScale: 1 };

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body>
        <nav className="navbar navbar-light">
          <div className="container">
            <Link className="navbar-brand" href="/">conduit</Link>
            <ul className="nav navbar-nav pull-xs-right">
              <li className="nav-item"><HomeLink /></li>
              <li className="nav-item"><a className="nav-link" href="/login">Sign in</a></li>
              <li className="nav-item"><a className="nav-link" href="/register">Sign up</a></li>
            </ul>
          </div>
        </nav>
        {children}
        <footer>
          <div className="container">
            <Link href="/" className="logo-font">conduit</Link>
            <span className="attribution">An interactive learning project. Code &amp; design licensed under MIT.</span>
          </div>
        </footer>
      </body>
    </html>
  );
}
