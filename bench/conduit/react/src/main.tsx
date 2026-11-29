import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createBrowserRouter, RouterProvider } from "react-router";
import "./conduit.css";
import Layout from "./Layout";
import Home, { loader as homeLoader } from "./Home";

const router = createBrowserRouter([
  {
    path: "/",
    Component: Layout,
    children: [
      { index: true, loader: homeLoader, Component: Home },
      { path: "tag/:tag", loader: homeLoader, Component: Home },
      { path: "article/:slug", lazy: () => import("./Article") },
    ],
  },
]);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <RouterProvider router={router} />
  </StrictMode>,
);
