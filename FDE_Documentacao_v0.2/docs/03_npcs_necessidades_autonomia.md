# FDE-03 — NPCs, necessidades, autonomia e decisões

> **Escopo principal:** comportamento individual do Core; interfaces e necessidades nativas são configuradas por adaptador. Consulte o [mapa de fronteiras](11_fronteiras_fde_laboratorio_adaptadores.md).

> **FDE v0.1 · Projeto de agentes individuais**  
> Dependências: [território](02_mundo_territorios_mapas.md), [recursos](05_recursos_economia_logistica_influencia.md), [tempo](07_motor_tempo_eventos_determinismo.md).

## 1. Premissa fundamental

**Todo NPC é uma pessoa antes de ser membro de uma facção.** Sua necessidade de comer, descansar, evitar riscos, estabelecer relações e sustentar uma vida pode entrar em conflito com ordens, carreira, lealdade ou ideologia. Afiliação é opcional e não substitui necessidades. Um independente pode viver numa área controlada por qualquer organização, pagar por serviços, ter contratos temporários e negociar com concorrentes sem jamais aceitar filiação.

NPCs não devem receber conhecimento onisciente do mundo nem decisões impulsionadas diretamente pelo desejo do jogador. A simulação depende de **utilidade percebida, restrições, compromissos e rotinas**.

## 2. Identidade e estado

```text
NPC {
  id, name, traits, skills, location, home?, workplace?,
  membership?: OrganizationId, roles: [OfficeId],
  health, alive, legal_status, reputation, money, inventory,
  needs, motivations, social_relations,
  known_facts, commitments, current_activity, schedule
}
```

Escolher `membership` singular no MVP simplifica a implementação, mas **contratos, residência e serviços não são membership**. Cargos podem conectar um indivíduo a uma organização; para múltiplas afiliações formais futuras, evoluir para relações explicitamente tipadas (`Membership`). Referências a NPC morto permanecem no histórico: morte não apaga identidade nem eventos.

## 3. Necessidades estilo The Sims 1

Proposta inicial de seis motivações 0–100, onde valor alto significa condição satisfeita:

| Necessidade | Redução | Ações restauradoras | Efeitos de baixa satisfação |
|---|---|---|---|
| Saciedade | Tempo, trabalho, esforço | Comer; obter alimentos | Urgência, debilidade, queda de produtividade |
| Energia | Trabalho, vigília | Dormir, repousar | Menor produtividade, indisponibilidade |
| Segurança percebida | Ameaças, violência, boatos | Fugir, abrigo, escolta | Evitação, migração, busca de proteção |
| Sociabilidade | Isolamento prolongado | Conversar, visitar | Busca de companhia, redução de bem-estar |
| Conforto | Moradia inadequada, clima | Abrigo, higiene básica futura | Preferir melhores locais e empregos |
| Bem-estar | Acúmulo de estresse, frustração | Lazer, recuperação, apoio | Alteração de tolerância ao risco e rotinas |

**Atenção:** fome, energia e saúde não são intercambiáveis. `health` permanece atributo separado. O motor não precisa copiar integralmente as barras de The Sims nem suas regras específicas.

Decaimento básico: `need_next = clamp(need_now - decay(activity, traits, environment) + relief(action), 0, 100)`. Usar aritmética fixa ou inteiros se operações de ponto flutuante colocarem reprodutibilidade em risco entre plataformas; definir estratégia no ADR arquitetural.

## 4. Sobrevivência e decisões

Cada agente possui uma lista de **ações factíveis**, gerada a partir de seus recursos, capacidade física, rotas, contexto jurídico e horários. Somente depois de filtrar pré-condições aplica uma política de escolha.

Proposta de pontuação ilustrativa:

`score(a) = ganhos_necessidades + benefício_econômico + valor_de_compromissos + afinidade - custo - risco_percebido - violação_de_princípios`.

Não impor escolha universal da ação com maior pontuação sem exceções: traços individuais (`aversão_ao_risco`, `altruísmo`, `disciplina`, `oportunismo`) alteram os pesos. Empates podem ser resolvidos por ID da ação ou sorteio determinístico. A política de decisão precisa registrar candidatos, restrições e pesos usados para explicabilidade.

### Exemplo

Um trabalhador independente recebe duas ofertas: transportadora paga 15 créditos por dia numa rota perigosa; serraria paga 10 numa área segura. Um trabalhador com filhos, pouca energia e elevada aversão ao risco pode escolher a serraria. Outro, com dívidas e elevada tolerância ao risco, pode escolher a transportadora. Nenhum precisa aderir politicamente a uma facção.

## 5. Filiação, emprego, residência e aliança são relações diferentes

| Relação | Significado | Pode coexistir com outra? |
|---|---|---|
| `member_of` | Participação organizacional formal | Sim, com residência/contrato |
| `employed_by` | Contrato de trabalho remunerado | Sim, mesmo sem filiação |
| `resident_of` | Habita um território | Sim, mesmo sob controle hostil |
| `supplied_by` | Compra ou recebe recursos | Sim, de múltiplas fontes |
| `protected_by` | Recebe proteção ou escolta | Sim, de um grupo sem filiação |
| `trusts` / `fears` | Percepções sociais | Sim, inclusive simultaneamente |
| `has_jurisdiction_over` | Relação institucional legal | Não implica associação voluntária |

Evitar inferir hostilidade de ausência de filiação. Cores de NPCs no dashboard representam membership e nunca são o único determinante de regras de comportamento.

## 6. Conhecimento, rumores e informação assimétrica

Modelar separadamente `WorldFact` (fato verdadeiro no estado de mundo) e `Belief` (crença de um ator). Uma crença contém assunto, valor alegado, fonte, confiabilidade percebida, idade e escopo. É possível afirmar falsamente que a Guarda está sem combustível; o NPC reage à percepção, não à verdade global.

No MVP, limitar ao conjunto de informações necessárias para decisões: segurança de rotas, preços observados, disponibilidade de emprego, reputação de fornecedores e perigo local. **Não simular difusão completa de rumores inicialmente**. Atualização por observação direta ou mensagens explícitas com validade temporal.

## 7. Estado de vida, situação legal e reputação

- **Morte:** definitiva para o agente; disponibilidades operacional e institucional cessam; cargo pode ficar vago; inventário exige regra de transferência.
- **Prisão:** estado jurídico/custódia, possivelmente temporário; não reduz automaticamente credibilidade nem elimina competência; impede ações que exigem liberdade física.
- **Desmoralização:** alteração social de credibilidade, baseada em evidência percebida, confiança e alcance; pode aumentar apoio de aliados ao mesmo tempo em que reduz apoio de outros grupos.
- **Absolvição:** muda status legal; não impõe recuperação automática de reputação.
- **Deserção/desfiliação:** encerra membership formal segundo regras; não altera instantaneamente todas as relações de confiança, posse ou conhecimento.

## 8. Rotina, trabalho e disponibilidade

Um dia simulado divide-se em 24 ticks, se 1 tick = 1 hora. Definir `Schedule` por janelas e prioridades, não por scripts rígidos. Agentes precisam de lógica para trocar ação quando faltam recursos ou surgem urgências. Uma atividade pode ser interrompida e retomada, sempre registrando compromissos e reservas/consumos de recursos corretamente.

Exemplo de rotina: dormir 22h–06h; buscar comida 06h; trabalhar 08h–17h; socializar 18h; reagir a perigo a qualquer momento. A rotina não é uma garantia: fome, prisão e fechamento da estrada podem impedi-la.

## 9. Interações sociais mínimas

Contrato de emprego, compra/venda, conversa de informação e prestação de serviço constituem a primeira camada. Relações pessoais avançadas, namoro, família, memória de combates e vinganças individuais ficam para fases posteriores, tanto por foco de produto quanto pelo cuidado com sobreposições com patentes de terceiros.

## 10. Testes de aceitação

1. Um NPC sem filiação consegue consumir alimentos e trabalhar para uma empresa, permanecendo independente.
2. Território controlado pela Guarda não torna todos os residentes membros dela.
3. Sem dinheiro e com fome, NPC tenta alternativas factíveis (trabalho, ajuda, migração); não cria comida sem custo.
4. Membro cuja organização deixa de pagar pode faltar, buscar novo trabalho ou desertar conforme traços/regras.
5. Prisão bloqueia patrulhamento, mas não impede a persistência do histórico, do cargo ou de vínculos pessoais.
6. NPC escolhe uma rota com base em sua percepção; informação falsa pode gerar decisão subótima sem falha lógica.
7. Alterar a câmera de observação não muda decisões.
8. Duas execuções com mesmo cenário, seed e comandos geram escolhas idênticas.

## 11. Dúvidas de implementação

Determinar frequência de atualização de necessidades, precisão numérica, persistência dos NPCs de fundo e transição entre agregado ↔ persistente; decidir se a duração de ações admite frações de tick. Detalhes de `AgentScheduler` ficam em [FDE-07](07_motor_tempo_eventos_determinismo.md); a estrutura Rust em [FDE-08](08_arquitetura_rust_api_dados.md).


## 12. Necessidades base e necessidades mapeadas por jogo

Necessidades individuais são capacidades configuráveis, não obrigação de modificar as barras nativas do jogo. No laboratório o conjunto proposto é saciedade, energia, segurança, socialização, conforto e bem-estar. Em um mod, o adaptador deve classificar cada necessidade como `native_observed`, `fde_synthetic`, `mapped_aggregate` ou `unsupported`. Não subtrair fome no FDE e no jogo simultaneamente sem um contrato explícito que evite efeitos duplicados.

Se um NPC de Fallout 4 não tiver uma barra nativa equivalente a socialização, o FDE pode simular esse indicador de maneira abstrata sem afirmar que ele existe na interface do jogo. Afiliação política, residência, trabalho e dependência continuam independentes do ambiente. Ver [FDE-11](11_fronteiras_fde_laboratorio_adaptadores.md) e [FDE-14](14_protocolo_adapter_sincronizacao.md).
