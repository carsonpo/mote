"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";

export function HomeLink() {
  const path = usePathname();
  return <Link className={path === "/" ? "nav-link active" : "nav-link"} href="/">Home</Link>;
}
