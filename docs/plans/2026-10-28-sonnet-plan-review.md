> **Status: histórico / debriefing — NÃO é o caminho de implementação.** O caminho
> autoritativo é o plano de Sol (Codex) em
> [`2026-10-28-g07-g17-simul-tick.md`](2026-10-28-g07-g17-simul-tick.md). Sol avaliou esta
> revisão em 2026-10-28T16:32Z: incorporou os ajustes que cabiam (orçamento de eventos,
> reconstrução da população no reset, escala dos estoques, obrigações concorrentes, ProRata
> multirrecurso) e registrou que nem tudo se aplica — o hash v1 já contém
> `pipeline_version`, e Rayon fica no runtime, sem dependência nova no core. Em caso de
> divergência entre esta revisão e o plano, prevalece o plano.
>
> **Proveniência:** saída de `claude -p --model sonnet` (claude-sonnet-5-5) revisando o
> plano em [`2026-10-28-g07-g17-simul-tick.md`](2026-10-28-g07-g17-simul-tick.md), capturada na
> sessão Codex `01a18346-652a-7ab3-9ba2-35fb531ab2c0` em 2026-10-28T16:31Z. Texto verbatim.

# Parecer de revisão do plano G07 → G17 → simul-tick

Não executei nada nem vi o estado atual do repositório. Baseei-me no plano, no AGENTS.md, no ADR-0003 e em `scenario.rs`. Os números do ADR (34–36 s, 70%, 13%) são históricos e não valem como evidência atual. O ADR deve ser reescrito com medições novas.

## Parecer geral

O plano é coerente e bem ordenado. A direção está correta: double buffering estrito, claims por alternativa, host dono da autoridade, compatibilidade congelada só no G07 aceito. Aprovo com ressalvas. Há **7 bloqueadores**, todos de especificação. Se ficarem em aberto, a implementação vai decidir por conta própria, e isso vai contra o "test-first" do plano. Também há várias sugestões.

---

## Bloqueadores

### B1. Os limites escondidos em `laboratory()` tornam inviável o benchmark de 3000 atores (alta)

Remover o `> 100` e o `1..=30` não basta. O trecho mostra que a config fixa `max_events: 100_000`, `max_pending: 128`, `max_commands: 10_000` e `max_step_n`/`max_ticks`. Com 3000 atores e eventos de proposal, arbitration, admission, settlement e needs, `max_events` estoura em poucos ticks. O plano diz "testar budget e erros tipados", mas não diz que esses limites precisam derivar da população.

**Ajuste:**
- Definir uma regra explícita e versionada (`events_per_actor_per_tick × população × ticks`, com folga declarada).
- Garantir que, com população 30, o resultado seja idêntico ao atual.
- Adicionar um teste que falha se qualquer constante numérica de limite sobreviver sem origem declarada. Um grep por `100`, `30` e `128` nos crates de runtime e server serve como RED inicial.
- Registrar o que significa "orçamento": por tick ou total.

### B2. `reseed()` quebra com população variável (alta)

`reseed` chama `Self::laboratory(seed)` e depois sobrescreve `config` com `self.config.clone()`. Isso copia `config.actors` e os limites antigos. Hoje funciona só porque a população é sempre 30. Com `LaboratoryOptions.population`:
- `laboratory: bool` precisa virar `Option<LaboratoryOptions>` (ou equivalente), com bump de `SCHEMA_VERSION`.
- `reseed` precisa reconstruir com as options preservadas.
- `config.actors` e os limites derivados da população precisam ser recomputados. O tuning do usuário é preservado, mas não os campos derivados.

**Ajuste:**
- Teste RED: `reseed` com população 101 mantém 101 atores e as contas correspondentes.
- Separar na config o que é tuning (preservar) do que é derivado (recomputar).
- Em cenário custom, `--population` conflitante com `people.len()` deve dar erro tipado. Ignorar em silêncio contradiz "nenhuma mudança silenciosa".

### B3. A regra de escala das quantidades iniciais não está definida (alta)

Hoje a loja tem 3.000.000 de food e de credits, e cada pessoa tem 10.000 de credits e 2.000 de food. Qualquer regra de escala muda a escassez, e com ela o resultado de todos os experimentos.

**Ajuste:**
- Adotar uma regra per-capita para o fornecedor (por exemplo, 100.000 por pessoa, o que dá 3.000.000 em N=30).
- Exigir que N=30 reproduza byte a byte o mundo atual. É o oráculo de regressão da fase A.
- Usar multiplicação checada (`N × per_capita`) com erro tipado em overflow de `Quantity`.
- O SHA256 por (seed, id) já torna as necessidades das primeiras 30 pessoas independentes de N. Preservar isso e testar.
- Declarar que o SHA256 do cenário não é o RNG SplitMix64 do v2. São mecanismos distintos com domínios distintos.

### B4. Orçamento disputável vs. obrigações e produção do mesmo tick (alta)

"Orçamento = N − reservas − débitos de obrigações anteriores" é ambíguo. Salários e pagamentos devidos no tick (fase 4) e insumos de produção (fase 3) escrevem em N+1. Se o orçamento das admissões ignorá-los, o commit pode gerar overdraft ou rejeição em cascata. Se os usar, é preciso declarar como.

**Ajuste:**
- Obrigações vencidas em t e insumos de produção entram como **pré-claims de classe prioritária** no mesmo plano, deduzidas do orçamento disputável.
- Escrever isso no ADR.
- Teste: saldo = salário devido + custo da admissão, com resultado independente da ordem de aplicação.

### B5. Morte, custódia e invalidação durante o tick (alta)

Entradas autoritativas congeladas são tratadas pela elegibilidade em N. O caso em aberto é a morte ou prisão **produzida dentro do tick**, nas fases 3, 4 e 8, depois de as propostas já terem sido calculadas. O plano diz "bloqueiam efeitos incompatíveis antes do commit", mas não define:
- A matriz de incompatibilidade (admissão de trabalho vs. prisão; viagem vs. morte; pagamento a morto).
- O destino dos claims liberados por um ator invalidado. Voltam ao fallback? Ficam ociosos? Sem recálculo, o mais coerente é ficarem ociosos na rodada 0 e disponíveis só pela regra de resíduo do fallback. Escolher uma opção e documentá-la.
- Quem vence se a invalidação e a admissão colidem: a invalidação, por ser autoritativa.

**Ajuste:** adicionar a matriz como tabela no ADR e testes de morte idempotente, morte do mesmo ator no mesmo tick de uma admissão e morte do contraparte.

### B6. ProRata multirrecurso tem lacunas algorítmicas (alta)

A regra "mínimo de lotes completos permitido pelo conjunto" é correta como invariante, mas o algoritmo está incompleto:
- Quotas por recurso calculadas de forma independente (maiores restos) podem dar a um ator o resto em R1 e não em R2. O mínimo então desperdiça R1.
- Falta definir o teto por pedido (water-filling). Ator que pede menos que a cota deixa sobra. Redistribuir sem limite viola "sem redistribuição ilimitada", mas não redistribuir também precisa ser uma escolha declarada.
- Mistura de claims divisíveis e indivisíveis (slots, capacidade) sobre o mesmo recurso: qual classe resolve primeiro? "Prioridade estável" de indivisíveis é por ID ou seeded?
- Acoplamento entre recursos: o ator ganha o slot e perde o saldo. O slot fica desperdiçado.

**Ajuste:** especificar um algoritmo de passo único e finito. Cota em unidades proporcional ao pedido, depois `floor(cota_r / custo_r)` em lotes, depois o mínimo por ator. Em seguida, **uma** passada fixa de redistribuição de lotes inteiros do resíduo, na ordem de resto decrescente e ID. Claims atômicos por alternativa. Propriedades obrigatórias, com teste de propriedade:
- conservação;
- nenhum overalloc;
- zero lotes recusa sem custo;
- invariância à ordem de entrada;
- soma exata no caso de um recurso divisível.

### B7. O "estrito" do double buffering precisa fixar a semântica de needs e de fase (média-alta)

O plano diz que todos leem N. Mas o ADR atual faz proposals sobre `S1` pós-needs, e a scheduler da seção B tem 9 fases sequenciais em que as decisões leem produção e entregas já aplicadas. Em v2, as propostas leem necessidades pré-update (N), ou seja, defasadas em um tick? Isso é uma escolha de domínio que muda os resultados.

**Ajuste:**
- Declarar que as fases 2–6 do scheduler são v1 e que v2 tem uma tabela própria de fases (plano de leitura em N, aplicação ordenada em N+1).
- Documentar a defasagem das necessidades.
- Esclarecer a terminologia: "N" é o estado no início do tick, e "N+1" é o estado publicado ao fim dele. "Disponível para decisões seguintes" significa o próximo tick, ou a rodada de fallback apenas com orçamento residual de N.
- Garantir que o planejador somente leitura da fase A seja reutilizável por v2 sem ler `World` mutado. Um teste que inverte a ordem de commit e confere os resultados cobre isso.

---

## Achados importantes (não bloqueiam, mas devem entrar)

1. **RNG (média).**
   - SplitMix64 é um finalizador, não um hash multi-campo. Especificar a codificação injetiva (campos de largura fixa LE, tag de domínio por sistema) e como encadear as mixagens.
   - Fixar o algoritmo de redução de faixa (rejeição ou multiplicação 128-bit, com viés declarado).
   - Decidir se a prioridade seeded é global por (seed, tick, ator) ou por disputa (inclui recurso/claim). Global faz o mesmo ator vencer tudo no tick. Recomendo por disputa.
   - Colisão de 64 bits deve ser testada com colisão injetada, desempate por ID.

2. **Vínculo de plano a snapshot (média).** "Planos vinculados a snapshot/regras" não deve exigir hash completo do estado por plano. Reusar o hash do fim do tick anterior (fase 9), mais a versão de regras e o frame id. Testar plano adulterado e plano obsoleto.

3. **Hash view e pipeline (média).** "Pipeline gravada em hash" conflita com "hash view v1 congelado". A view v1 deve permanecer byte a byte igual, sem o campo de pipeline. A view v2 usa tag de domínio distinta. Teste: golden v1 roda após todas as mudanças de v2.

4. **Rollback e memória (média).** "Histórico compartilhado imutável" (Arc ou estrutura persistente) afeta `Clone`/`Eq`/serde do `World`. O hash e o save não podem depender de compartilhamento. Para o buffer N+1, escolher entre delta pré-validado com aplicação infalível e clone só do estado operacional. Evitar clone do mundo inteiro por ator. O histórico nunca é truncado, então medir o crescimento de memória em 3000×24 e 240 ticks. Índices derivados ficam fora de save e hash, com teste de reconstrução igual ao incremental.

5. **Validação local por operação (média).** Risco de invariantes entre entidades escaparem. Exigir teste diferencial: validação completa em fronteiras e hash, comparada com a incremental após cada tick em testes e em propriedades.

6. **RED em trabalho de performance (média).** Refatoração sem mudança de comportamento não tem RED comportamental. Usar testes de caracterização do comportamento provisório atual (hash e eventos em N=30, 240 ticks) como rede de segurança da fase A. Para custo, usar contadores determinísticos (número de clones de `World`, de validações completas, de varreduras de histórico) em vez de tempo de parede. Tempo de parede só no harness de medição.

7. **Rayon (média).**
   - `&World` precisa ser `Sync`. Verificar que não há `Rc`/`RefCell`/`Cell`.
   - Coleta ordenada por identidade, nunca pela ordem de conclusão.
   - Panic em worker vira erro tipado sem commit parcial. Testar com falha injetada.
   - O teste de fronteira "core-only" deve provar que `fde-core` não depende de Rayon.
   - Mudanças em `Cargo.toml` e `Cargo.lock` só pelo coordenador. O lock já está modificado.

8. **Fallback (média).** Definir o limite de custo: `k` alternativas máximas por ator, claims por alternativa e proposals por tick, com erro tipado de orçamento. A memória do plano é O(atores × alternativas × claims). Esclarecer se uma rodada de fallback só reavalia perdedores e quais claims liberados entram no resíduo (ver B5).

9. **Teste de justiça (média).** 30 atores idênticos, 1 slot, 4096 seeds: o valor esperado é ~136,5 vitórias por ator (σ ≈ 11,5). Fixar a lista de seeds e uma tolerância declarada (por exemplo 5σ) para não ter teste instável. Para v1/stable, afirmar de forma determinística que o ator de menor ID vence sempre.

10. **ADR a atualizar além do double buffer.** O critério de entrada 3 ("benchmark prova necessidade") conflita com a decisão do usuário de implementar de qualquer forma. A linha "no new dependencies" conflita com Rayon. `StableIdOrder` não "reproduz v1", é só comparativo. As medições históricas devem ser substituídas por novas. O documento original FDE permanece intacto.

11. **Lab e UI com 3000 pessoas (baixa-média).** Inspetores e snapshots por tick precisam de paginação ou virtualização, e o transporte precisa de resnapshot com tamanho medido. Isso é limite de apresentação, não de core. Declará-lo assim para não reintroduzir um teto disfarçado.

12. **Matriz de população (baixa).** Os testes de 3000 e 10000 não podem ser pulados silenciosamente. Se forem `ignored` ou exigirem release, o fechamento deve registrar que foram executados e com qual saída. Se não couber, registrar como gap.

13. **Escopo.** G07 inclui servidor, Vue, mapas 24x24 e 32x32 e profiler de browser. Considerar um critério de corte explícito, para que o atraso do addon de laboratório não bloqueie a aceitação do core.

---

## Pontos fortes (manter)

- Pipeline fixa por época, sem reinterpretar save entre pipelines.
- Resultado independente de threads, fora de save, eventos e hash.
- Fallback sem recálculo de utilidade e com alternativas calculadas em N.
- Distinção entre unsupported, unavailable e zero nas métricas.
- Timeout ou orçamento esgotado como falha explícita.
- "Capacidade não é estoque" nos claims.

## Resumo para decisão

| Tipo | Itens |
|---|---|
| Bloqueadores (resolver antes de implementar) | B1 limites derivados, B2 reseed/options, B3 escala inicial, B4 obrigações como pré-claims, B5 matriz de morte/custódia, B6 algoritmo ProRata multirrecurso, B7 semântica de fases e needs |
| Fortemente recomendados | RNG (codificação, redução, escopo por disputa), hash v1 sem campo de pipeline, estratégia de rollback/memória, caracterização como RED para performance, Rayon (Sync, panic, boundary), limites de fallback, tolerância do teste de justiça, ADR atualizado |
| Sugestões | paginação da UI, execução registrada dos testes grandes, corte de escopo do addon |

Antes de qualquer implementação: reexecutar o baseline atual (testes e medições) e registrá-lo, já que nenhuma contagem anterior vale como evidência.