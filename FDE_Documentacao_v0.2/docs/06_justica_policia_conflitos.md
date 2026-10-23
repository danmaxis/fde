# FDE-06 — Polícia, justiça, infrações e conflitos

> **Escopo principal:** regras sociais/jurídicas do Core; ações policiais físicas no jogo dependem de capacidades do adaptador. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Domínio institucional e jurídico simulado**  
> Este documento define **mecânicas fictícias de jogo**, não descreve nem recomenda procedimentos policiais reais.

## 1. Por que órgãos de justiça também são facções?

A simulação trata polícia, promotorias, tribunais e órgãos de fiscalização como **organizações com recursos, cargos, pessoal, interesses internos e restrições operacionais**. Elas compartilham a infraestrutura institucional com empresas, guildas, militares e organizações clandestinas, mas não devem possuir automaticamente os mesmos poderes jurídicos.

**Autoridade legal ≠ capacidade efetiva:** o tribunal pode emitir uma decisão, mas sua execução depende de competência, meios e cooperação de outros órgãos; a polícia pode reunir provas, mas não tem, por isso, autorização genérica para julgar.

## 2. Tipos de organização institucional

| Tipo | Competências ficcionais possíveis | Limites necessários |
|---|---|---|
| Polícia/guarda | Patrulha, investigação, detenção autorizada | Jurisdição e regras de competência |
| Agência fiscalizadora | Inspeção, sanção administrativa | Não condena criminalmente sem processo próprio |
| Promotoria/órgão acusador | Apresenta acusações e pedidos | Depende de provas e foro competente |
| Tribunal | Julga e emite decisões | Independência variável pelo regime; processo rastreável |
| Governo executivo | Orçamento e políticas públicas | Sujeição ao sistema jurídico modelado |
| Organização criminosa | Comércio ilegal, proteção coercitiva | Não equivale a poder legal, ainda que controle área |

A precisão jurídico-histórica pode ser perfil de cenário. O FDE não precisa simular uma legislação real universal: apenas fornecer motor para competências e processos explícitos.

## 3. Estados de um caso

```text
ObservedIncident → Reported → UnderInvestigation
  → InsufficientEvidence / Archived
  → Accused → Hearing → Convicted / Acquitted
  → Appeal(optional) → Finalized
```

É permitido que um mundo use caminhos distintos, mas cada transição deve ter pré-condições verificáveis, autoridade responsável, custo e evento causal. **Acusado ≠ culpado; detido ≠ condenado; desacreditado ≠ legalmente punido**. O resultado jurídico e a reputação social permanecem separados.

## 4. Dados mínimos de processos e evidências

```text
LegalCase { id, jurisdiction, subject, complainant?, allegations,
            evidence_refs, assigned_investigators,
            court?, stage, filings, deadlines, outcomes }
Evidence { id, source_actor?, origin_event, reliability,
           accessibility, timestamp_tick, legal_admissibility }
Order { id, issuing_authority, target?, action, scope, expiry }
```

Provas não precisam ser minijogos complexos no MVP. Podem resultar de observação, registros comerciais ou denúncias. Evitar que o motor converta uma única pontuação `evidence > 50` em condenação automática universal: política do tribunal e requisitos do cenário determinam desfechos, com insumos explicitados no debug.

## 5. Prisão, custódia e disponibilidade

Prisões são eventos de estado de custódia, não remoção equivalente a morte. Diferenciar:

- ordem emitida vs. executada;
- prisão temporária vs. pena cumprida;
- custódia física vs. cargo administrativo;
- absolvição vs. restabelecimento de confiança.

Se um NPC é detido, verificar se sua organização mantém salários, pode nomear interino, consegue receber correspondência ou transferir poderes. A aplicação desses efeitos depende de regras, não de um resultado predeterminado por tipo de evento.

## 6. Desmoralização e reputação

Reputação é **por observador ou grupo**, não exclusivamente global. Alegações, provas públicas, julgamento, propaganda e notícias modificam a percepção de agentes com acesso à informação. Uma acusação falsa pode prejudicar a autoridade que a promove; um condenado pode ainda receber apoio de seus seguidores. Guardar sempre `source`, `confidence`, `audience` e causa.

Para o MVP, reputação pode variar por organização/grupo e lugar; não é necessário implementar um mecanismo sofisticado de rumor viral.

## 7. Capacidade das instituições judiciais

Polícia consome efetivo, transporte, combustível, infraestrutura e tempo. Tribunais consomem disponibilidade de julgadores, servidores e instalações; promotorias consomem investigadores/procuradores e informações. Filas de processos crescem quando entrada > capacidade, gerando atrasos verificáveis. Corrupção e favoritismo **podem** fazer parte de cenários futuros, mas exigem regras de conflito de interesses e comportamento para não se resumirem a um fator aleatório sem explicação.

Uma região pode ter competência legal plena e capacidade operacional zero. A ausência de patrulhas afeta risco nas estradas, mas não revoga automaticamente jurisdição.

## 8. Organização criminosa versus facção de lei

Ambas disputam recursos e posições, porém uma pode exercer atividades clandestinas e a outra processos legais. Um sindicato ilegal pode controlar mercados de forma informal e ainda ter contratos legítimos. Um órgão de lei pode depender de um fornecedor investigado. Essas relações podem coexistir e gerar tensões, mas não devem forçar hostilidade permanente em toda interação.

Cadeia exemplo:

1. Contrabandistas aumentam receitas quando fiscalização cai.
2. Conseguem pagar melhor a transportadores independentes.
3. A guarda obtém recursos para ampliar patrulhas.
4. Um magistrado indefere parte das medidas por insuficiência de provas.
5. Aumenta a confiança de cidadãos no tribunal, enquanto a guarda procura melhorar seu trabalho investigativo.

Não usar «ordem de prisão» como botão instantâneo de remoção de NPC: modelar recursos, competência, execução e possíveis falhas de maneira proporcional ao nível de detalhe.

## 9. Conflitos não precisam ser militares

`Conflict` pode envolver competição comercial, dissidência institucional, litígio, disputa territorial, bloqueio logístico ou hostilidade armada. No MVP, conflitos armados serão representados por eventos estratégicos e custos agregados, **não** por combate tático detalhado. O mapa pode mostrar regiões de tensão sem gerar automaticamente encontros de batalha.

## 10. Capacidades especiais por adaptador de mod

Em um RPG, NPCs de quest e facções nativas podem estar protegidos. O adaptador define `can_arrest`, `can_kill`, `can_modify_affiliation`, `can_override_hostility`, `can_replace_office_holder`. Se não puder executar comando de prisão, o core não deve assumir que a prisão aconteceu; manter pendência ou falha reconciliável. Nunca aplicar coerção jurídica fictícia como substituto de script essencial quebrado.

## 11. Testes de aceitação

- Denúncia sem prova suficiente não gera condenação obrigatória.
- Prisão de líder aciona disponibilidade e eventual delegação, sem apagar a organização.
- Tribunal sem pessoal acumula casos, não os encerra magicamente.
- Guarda sem combustível não executa patrulha, mesmo se tiver competência legal.
- Reputação pode permanecer baixa após absolvição sem bug no estado jurídico.
- Organizações de lei podem entrar em disputa de jurisdição sem tornar todos os seus agentes automaticamente inimigos.
- A mesma infração é avaliada segundo o perfil jurídico do cenário, com trilha causal documentada.

## 12. Pendências

Definir o primeiro *legal profile* do cenário (fictício), mecanismo de testes de prova, parâmetros de prazo e quais casos ganham NPCs processuais explícitos. O foco inicial será modelar investigação simples, detenção e restituição de disponibilidade; acusação, julgamento e recursos são extensões estruturadas e graduais.


## 13. Justiça sem mapa e limites da projeção

Casos, acusações, credibilidade, jurisdição institucional e decisões processuais não exigem geometria. A custódia **física** de um NPC nativo, entretanto, exige mecanismo concreto no jogo e confirmação do adaptador. Na ausência disso, o Core pode marcar restrições institucionais virtuais apenas quando a UI declarar que não há prisão física confirmada. Não representar uma alteração de papel institucional como prisão nativa. Ver [FDE-14](14_protocolo_adapter_sincronizacao.md).
