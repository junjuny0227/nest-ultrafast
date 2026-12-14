// An async configuration factory, declared as a function.
export default async function settings() {
  return { fromLoad: `${process.env.FROM_FILE}+${process.env.SHARED}`, region: process.env.REGION ?? 'none' };
}

function regionFactory() {
  return { name: process.env.REGION, upper: process.env.REGION === 'eu' };
}

export const region = regionFactory;
