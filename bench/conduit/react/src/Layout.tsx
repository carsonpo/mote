import { Link, NavLink, Outlet, ScrollRestoration } from "react-router";

export default function Layout() {
  return (
    <>
      <nav className="navbar navbar-light">
        <div className="container">
          <Link className="navbar-brand" to="/">conduit</Link>
          <ul className="nav navbar-nav pull-xs-right">
            <li className="nav-item">
              <NavLink className="nav-link" to="/" end>Home</NavLink>
            </li>
            <li className="nav-item"><a className="nav-link" href="/login">Sign in</a></li>
            <li className="nav-item"><a className="nav-link" href="/register">Sign up</a></li>
          </ul>
        </div>
      </nav>
      <Outlet />
      <footer>
        <div className="container">
          <Link to="/" className="logo-font">conduit</Link>
          <span className="attribution">An interactive learning project. Code &amp; design licensed under MIT.</span>
        </div>
      </footer>
      <ScrollRestoration />
    </>
  );
}
