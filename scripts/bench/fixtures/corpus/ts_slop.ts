export async function cargar(url: string): Promise<any> {
  const res = await fetch(url);
  console.log(res);
  return res.json();
}

export function ejecutar(codigo: string) {
  return eval(codigo);
}
