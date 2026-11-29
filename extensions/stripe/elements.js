// Glue to Stripe.js for elements.mote (OPTIONAL: see that file). window.Stripe is there
// because elements.mote says `extern script "https://js.stripe.com/v3/"`, which runs first.
let stripe = null;
let elements = null;

export function stripeElementsMount(el, key, secret) {
  if (!el.isConnected) return;
  stripe = window.Stripe(key);
  elements = stripe.elements({ clientSecret: secret });
  const form = elements.create("payment");
  form.mount(el);
  el.addEventListener("mote:gone", () => form.destroy(), { once: true });
}

// Confirms a payment intent's secret (pi_…_secret_…) or a setup intent's (seti_…). A method
// that needs another page (a bank's) goes there and comes back to `back`; else the answer is
// here: {status, error}.
export async function stripeElementsConfirm(secret, back) {
  if (!stripe || !elements) return { status: "", error: "the payment form is not drawn yet" };
  const setup = secret.startsWith("seti_");
  const asked = { elements, confirmParams: { return_url: back }, redirect: "if_required" };
  const r = setup ? await stripe.confirmSetup(asked) : await stripe.confirmPayment(asked);
  if (r.error) return { status: "", error: String(r.error.message ?? "the payment was not taken") };
  const it = setup ? r.setupIntent : r.paymentIntent;
  return { status: String(it?.status ?? ""), error: "" };
}
