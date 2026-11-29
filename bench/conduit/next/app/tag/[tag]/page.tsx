import { Home } from "../../home";

export default async function Page({ params, searchParams }: { params: Promise<{ tag: string }>; searchParams: Promise<{ page?: string }> }) {
  const [{ tag }, { page }] = await Promise.all([params, searchParams]);
  return <Home tag={decodeURIComponent(tag)} page={Number(page ?? "1")} />;
}
