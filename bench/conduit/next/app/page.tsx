import { Home } from "./home";

export default async function Page({ searchParams }: { searchParams: Promise<{ page?: string }> }) {
  const { page } = await searchParams;
  return <Home tag="" page={Number(page ?? "1")} />;
}
