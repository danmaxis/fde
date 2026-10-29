/** Presentation aliases for generated placeholder names. Canonical records and IDs stay intact. */
const given = ['Ana', 'Bruno', 'Clara', 'Diego', 'Elisa', 'Felipe', 'Gabriela', 'Hugo', 'Inês', 'João',
  'Karina', 'Lucas', 'Marina', 'Nicolas', 'Olívia', 'Pedro', 'Queila', 'Rafael', 'Sofia', 'Tiago',
  'Úrsula', 'Vítor', 'Wanda', 'Xavier', 'Yasmin', 'Zeca', 'Beatriz', 'Caio', 'Diana', 'Eduardo']
const family = ['Silva', 'Costa', 'Almeida', 'Santos', 'Oliveira', 'Pereira', 'Souza', 'Lima', 'Ferreira', 'Rodrigues',
  'Martins', 'Rocha', 'Ribeiro', 'Carvalho', 'Gomes', 'Araújo', 'Mendes', 'Barbosa', 'Teixeira', 'Moreira',
  'Correia', 'Nunes', 'Vieira', 'Cardoso', 'Dias', 'Monteiro', 'Freitas', 'Moura', 'Castro', 'Batista']

export function personDisplayName(id: number | string, recorded: unknown): string {
  const numeric = Number(id)
  if (typeof recorded !== 'string' || recorded !== `Person ${id}` || !Number.isSafeInteger(numeric) || numeric < 1)
    return typeof recorded === 'string' ? recorded : `Person ${id}`
  const index = numeric - 1
  const group = Math.floor(index / given.length)
  const name = `${given[index % given.length]} ${family[(index % family.length + group % family.length) % family.length]}`
  const cycle = Math.floor(group / family.length)
  return cycle === 0 ? name : `${name} (${cycle + 1})`
}
