# FDE-04 — Facções, governança, cargos e ciclo de vida

> **Escopo principal:** instituições do Core; facções nativas e sua representação pertencem ao adaptador. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Instituições e organizações**  
> Dependências: [agentes](03_npcs_necessidades_autonomia.md), [recursos](05_recursos_economia_logistica_influencia.md), [justiça](06_justica_policia_conflitos.md).

## 1. A organização como entidade autônoma

Uma facção não é apenas uma cor, um time de combate ou um valor de reputação. Ela é uma **organização persistente** com objetivo, membros, recursos, regras, estrutura decisória, ativos e relações externas. Um tribunal, uma guarda municipal, uma gangue, uma empresa, uma associação de moradores e um exército usam a mesma estrutura de base, mas possuem **competências e processos distintos**.

As organizações têm autonomia parcial: seu funcionamento resulta de decisões de indivíduos, regras institucionais, recursos e pressões externas. O simulador não deve transformar automaticamente o desejo do líder em ação executada.

## 2. Modelo de organização

```yaml
organization:
  id: regional_guard
  type: law_enforcement
  charter: enforce_regional_law
  governance:
    model: appointed_command
    decision_policy: chain_of_command
    succession: deputy_if_eligible
  resources: { credits: 200, fuel: 40, food: 20 }
  capacities: { patrol: 3, investigation: 1 }
  legitimacy: 64
  cohesion: 72
  members: [npc_01, npc_02]
  offices: [commander, deputy, investigator]
```

Esse exemplo é ilustrativo; os campos canônicos serão versionados nos schemas e podem ser normalizados por ID.

## 3. Pessoa, membro e cargo não são sinônimos

**Office:** posto abstrato que continua existindo após morte ou prisão do ocupante, com requisitos, atribuições, escopo e regra de vacância. **OfficeAssignment:** período durante o qual o indivíduo o ocupa, registrando início e fim. **Membership:** relação da pessoa com a organização, não pressupõe posse de cargo. **Delegation:** atribuição temporária de autoridade quando um cargo principal está vago ou indisponível.

Invariantes: no máximo um ocupante titular por cargo singular; `dead` não pode ocupar cargo operacional ativo; uma prisão pode gerar *acting occupant* sem apagar o titular, conforme regra; transferências de mandato preservam histórico.

## 4. Modelos de governança propostos

| Modelo | Processo decisório | Falha característica |
|---|---|---|
| Comando hierárquico | Autoridade ordenada por cargo/delegação | Dependência de liderança e coordenação |
| Conselho | Deliberação com quórum/votos | Atraso e bloqueio por coalizões |
| Democracia | Representação/eleições periódicas | Instabilidade de apoio e agenda |
| Diretoria empresarial | Conselho, acionistas ou contratos | Incentivos financeiros conflitantes |
| Organização carismática | Autoridade concentrada na pessoa | Sucessão frágil e fragmentação |
| Rede descentralizada | Acordos locais com autonomia | Coordenação global limitada |

Para o MVP, implementar **comando simples** e **sucessão por substituto elegível**. As demais políticas devem ser parametrizáveis e registradas como extensões, não *stubs* que prometem comportamento inexistente.

## 5. Estado institucional e resiliência

Não reduzir facção a `power_score`. Medir múltiplas dimensões: `legitimacy`, `cohesion`, `administrative_capacity`, `economic_resilience`, `operational_readiness`, `external_dependence`. Não transformar todas em moeda universal; representar indicadores dimensionados, com origem identificável e atualização determinística.

**Resiliência** mede capacidade de manter funções após perdas. Uma guarda com vice nomeado, reservas e contratos diversificados pode manter operações depois da morte do comandante. Uma rede criminosa dependente de um financiador pode perder logística e fragmentar-se.

## 6. Morte, prisão e desmoralização de líderes

Sequência institucional:

1. Evento físico, jurídico ou reputacional modifica a disponibilidade/credibilidade de um indivíduo.
2. `OfficeSystem` verifica restrições da função e o estatuto.
3. Se necessário, abre vacância, suspensão ou delegação.
4. `GovernanceSystem` identifica sucessores/coalizões, custos e prazos.
5. `CapacitySystem` recalcula quais operações podem continuar.
6. Outras organizações observam os resultados **conforme acesso à informação**, não por telepatia.

Uma desmoralização pode não remover ninguém: basta diminuir apoio e capacidade de conseguir cooperação. Prisão não equivale à condenação; morte não equivale a deslegitimação. Um líder morto pode virar símbolo que fortalece a coesão.

## 7. Cisões e novas facções como capacidade opcional

Três políticas por cenário/adaptador:

- `fixed`: preserva organizações; crises se resolvem por substituição, colapso operacional e mudanças internas.
- `internal_only`: permite grupos dissidentes e coalizões, mantendo identidade de facção externa.
- `dynamic`: permite fundar, dividir, fundir e dissolver organizações completas, **somente quando a plataforma consegue materializar o resultado**.

O **núcleo genérico** pode ter capacidades organizacionais mais amplas que o jogo-alvo. O fluxo deve sempre verificar pré-condições e capacidade do adaptador **antes de confirmar** criação nativa. Em Fallout 4 ou RDR2, grupos internos podem existir na simulação sem fingir que o jogo criou uma facção completa. Em Bannerlord/RimWorld, adaptadores avançados podem representar organizações novas sob condições específicas.

### Condições para cisão

Liderança dissidente elegível + base de membros + recursos de manutenção + apoio político + infraestrutura/local de operação. Não realizar cisão apenas porque um limite numérico caiu. Se a separação não for suportada, reter crise interna e materializar efeitos operacionais compatíveis. Registrar `TransformationDenied` ou `TransformationDowngraded` com causa.

## 8. Relações entre organizações

Grafo direcionado com propriedades separadas: confiança, hostilidade, dependência de recursos, cooperação jurídica, acordos e obrigações. A guarda pode depender do fornecimento de água de uma empresa ao mesmo tempo que investiga sua diretoria. Facções podem competir num mercado e cooperar na defesa de uma ponte.

Jamais inferir vínculo diplomático apenas pela cor da facção na UI ou por afinidade pessoal de seu líder.

## 9. Exemplos narrativos sistêmicos

**Sucessão tranquila:** comandante morre; vice assume conforme estatuto; patrulhas mantidas devido a estoques e pessoal; legitimidade cai pouco. **Crise de conselho:** presidente preso; conselho discute interino; contratos atrasam; fornecedores encarecem operações. **Fragmentação em modo limitado:** gangue perde financiadores e chefes, surgem departamentos dissidentes, mas pertencem à mesma facção nativa no jogo; o adaptador reduz ocupação das bases em vez de criar novo time de combate.

## 10. Critérios verificáveis

- Remover líder não remove organização nem todos os seus recursos.
- Sucessão escolhe candidato elegível e registra fundamentos.
- Ausência de candidato reduz capacidade de decisões que exigem aquele cargo.
- Grupo interno não muda automaticamente a hostilidade nativa de NPCs em adaptador `internal_only`.
- Configuração `fixed` rejeita criação autônoma de nova facção.
- Uma facção pode manter recursos e perder legitimidade ou legitimidade e ficar sem recursos; são eixos independentes.

## 11. Fora de escopo inicial

Coalizões multipartidárias complexas, votação legislativa completa, revoluções com dezenas de subgrupos, genealogia dinástica e geração automática de constituições. Preparar interfaces para posterior extensão; não comprometer MVP com simulação política detalhada demais.


## 12. Independência em relação ao espaço e às facções nativas

A organização do Core é uma pessoa jurídica/social simulada, não necessariamente um objeto `Faction` nativo. Cargo, mandato, governança, decisão e cisão interna funcionam sem coordenadas. O adaptador pode projetar somente consequências observáveis e permitidas, como orçamento de patrulhas ou comércio. Criação de facção nativa deve ser confirmada individualmente, não deduzida de `OrganizationCreated` no FDE. Em jogos com estruturas rígidas, `fixed` ou `internal_only` evitam personagens aparentemente aliados na simulação mas hostis no jogo. [FDE-14](14_protocolo_adapter_sincronizacao.md).
