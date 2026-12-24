# 한글 수식 명세의 명령과 기호

기준은 한컴 「한글문서파일형식_수식 revision 1.3」 §1.1~1.2와 §2의 스크립트 예다. 표의 ‘지원’은 해석과 그리기 동작을 뜻한다. ‘지원(근사)’는 같은 구조를 그리되 한글의 글리프 모양, 자리 또는 치수와 차이가 있는 항목이다.

## 입력, 글씨체, 배치

| 입력 | 상태 | 동작 |
| --- | --- | --- |
| <code>~</code> | 지원 | 보통 입력 공백 |
| <code>`</code> | 지원 | 입력 공백의 1/4(0.125em) |
| <code>{ … }</code> | 지원 | 여러 항을 묶음 |
| <code>" … "</code> | 지원 | 공백이 있는 낱말 |
| <code>#</code> | 지원 | 줄 바꿈 |
| <code>&amp;</code> | 지원 | 열 맞춤 |
| <code>'</code> | 미지원 | §1.2.2에 적힌 작은 공백 해석은 적용하지 않는다. §1.1.2의 백틱을 작은 공백으로, 실제 저장 문서의 아포스트로피를 프라임으로 해석한다. |
| <code>rm</code> | 지원 | 정체·이탤릭·굵게 전환 |
| <code>it</code> | 지원 | 정체·이탤릭·굵게 전환 |
| <code>bold</code> | 지원 | 정체·이탤릭·굵게 전환 |
| <code>SCALE</code> | 지원 | 글자 크기 백분율 |
| <code>COLOR</code> | 지원 | RGB 지정 |
| <code>OVER</code> | 지원 | 가로선 있는 분수·가로선 없는 분수 |
| <code>ATOP</code> | 지원 | 가로선 있는 분수·가로선 없는 분수 |
| <code>SQRT</code> | 지원 | 근호·지수 근호. ROOT는 개발 문서에서도 사용 |
| <code>ROOT</code> | 지원 | 근호·지수 근호. ROOT는 개발 문서에서도 사용 |
| <code>OF</code> | 지원 | 근호·지수 근호. ROOT는 개발 문서에서도 사용 |
| <code>^</code> | 지원 | 오른쪽·왼쪽 위아래 첨자 |
| <code>SUP</code> | 지원 | 오른쪽·왼쪽 위아래 첨자 |
| <code>_</code> | 지원 | 오른쪽·왼쪽 위아래 첨자 |
| <code>SUB</code> | 지원 | 오른쪽·왼쪽 위아래 첨자 |
| <code>LSUP</code> | 지원 | 오른쪽·왼쪽 위아래 첨자 |
| <code>LSUB</code> | 지원 | 오른쪽·왼쪽 위아래 첨자 |
| <code>INT</code> | 지원 | 적분 기호·오른쪽 위아래 한계 |
| <code>OINT</code> | 지원 | 적분 기호·오른쪽 위아래 한계 |
| <code>DINT</code> | 지원 | 적분 기호·오른쪽 위아래 한계 |
| <code>TINT</code> | 지원 | 적분 기호·오른쪽 위아래 한계 |
| <code>ODINT</code> | 지원 | 적분 기호·오른쪽 위아래 한계 |
| <code>OTINT</code> | 지원 | 적분 기호·오른쪽 위아래 한계 |
| <code>FROM</code> | 지원 | 연산자에 붙이는 한계 |
| <code>TO</code> | 지원 | 연산자에 붙이는 한계 |
| <code>SUM</code> | 지원 | 큰 연산자·가운데 한계 |
| <code>PROD</code> | 지원 | 큰 연산자·가운데 한계 |
| <code>COPROD</code> | 지원 | 큰 연산자·가운데 한계 |
| <code>UNION</code> | 지원 | 큰 연산자·가운데 한계 |
| <code>INTER</code> | 지원 | 큰 연산자·가운데 한계 |
| <code>SMALLUNION</code> | 지원 | 본문 크기 기호 |
| <code>SMALLINTER</code> | 지원 | 본문 크기 기호 |
| <code>SMALLPROD</code> | 지원 | 본문 크기 기호 |
| <code>SMALLSUM</code> | 지원 | 본문 크기 기호 |
| <code>SMALLCOPROD</code> | 지원 | 본문 크기 기호 |
| <code>BIGG</code> | 지원(근사) | 뒤따르는 기호를 본문 크기로 표시 |
| <code>LEFT</code> | 지원(근사) | 내용 높이에 맞춘 괄호 |
| <code>RIGHT</code> | 지원(근사) | 내용 높이에 맞춘 괄호 |
| <code>NOT</code> | 지원 | 취소선 |
| <code>REL</code> | 지원(근사) | 관계 기호의 위아래에 항을 배치 |
| <code>BUILDREL</code> | 지원(근사) | 관계 기호의 위아래에 항을 배치 |
| <code>CASES</code> | 지원 | 왼쪽 중괄호와 정렬된 줄 |
| <code>PILE</code> | 지원 | 행 쌓기·열 맞춤 |
| <code>LPILE</code> | 지원 | 행 쌓기·열 맞춤 |
| <code>RPILE</code> | 지원 | 행 쌓기·열 맞춤 |
| <code>EQALIGN</code> | 지원 | 행 쌓기·열 맞춤 |
| <code>CHOOSE</code> | 지원 | 괄호 안에 두 항을 세로로 배치 |
| <code>BINOM</code> | 지원 | 괄호 안에 두 항을 세로로 배치 |
| <code>MATRIX</code> | 지원 | 행렬과 소괄호·대괄호·세로선 |
| <code>PMATRIX</code> | 지원 | 행렬과 소괄호·대괄호·세로선 |
| <code>BMATRIX</code> | 지원 | 행렬과 소괄호·대괄호·세로선 |
| <code>DMATRIX</code> | 지원 | 행렬과 소괄호·대괄호·세로선 |
| <code>COL</code> | 지원 | 열 순서 입력과 각 열의 정렬 |
| <code>LCOL</code> | 지원 | 열 순서 입력과 각 열의 정렬 |
| <code>RCOL</code> | 지원 | 열 순서 입력과 각 열의 정렬 |
| <code>LADDER</code> | 지원(근사) | 나눗셈 칸과 선·몫을 배치 |
| <code>SLADDER</code> | 지원(근사) | 나눗셈 칸과 선·몫을 배치 |
| <code>LONGDIV</code> | 지원(근사) | 나눗셈 칸과 선·몫을 배치 |
| <code>ACUTE</code> | 지원(근사) | 글자 위아래 장식 |
| <code>GRAVE</code> | 지원(근사) | 글자 위아래 장식 |
| <code>DOT</code> | 지원(근사) | 글자 위아래 장식 |
| <code>DDOT</code> | 지원(근사) | 글자 위아래 장식 |
| <code>HAT</code> | 지원(근사) | 글자 위아래 장식 |
| <code>CHECK</code> | 지원(근사) | 글자 위아래 장식 |
| <code>TILDE</code> | 지원(근사) | 글자 위아래 장식 |
| <code>BAR</code> | 지원(근사) | 글자 위아래 장식 |
| <code>VEC</code> | 지원(근사) | 글자 위아래 장식 |
| <code>DYAD</code> | 지원(근사) | 글자 위아래 장식 |
| <code>UNDER</code> | 지원(근사) | 글자 위아래 장식 |
| <code>ARCH</code> | 지원(근사) | 글자 위아래 장식 |
| <code>BOX</code> | 지원(근사) | 개발 문서에서 확인한 테두리와 윗줄·밑줄 |
| <code>OVERLINE</code> | 지원(근사) | 개발 문서에서 확인한 테두리와 윗줄·밑줄 |
| <code>UNDERLINE</code> | 지원(근사) | 개발 문서에서 확인한 테두리와 윗줄·밑줄 |
| <code>sin</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>cos</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>coth</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>log</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>tan</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>cot</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>ln</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>lg</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>sec</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>cosec</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>max</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>min</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>csc</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>arcsin</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>lim</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>Lim</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>arccos</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>arctan</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>exp</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>Exp</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>arc</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>sinh</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>det</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>gcd</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>cosh</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>tanh</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>mod</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>asin</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>acos</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>atan</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>lcm</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>if</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>for</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>and</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>hom</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>ker</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>deg</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>arg</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>dim</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |
| <code>Pr</code> | 지원 | 정체 예약어. lim·Lim은 가운데 한계, deg는 도 기호 |

## 기호

| 입력 | 상태 | 그리기 |
| --- | --- | --- |
| <code>Alpha</code> | 지원 | Α |
| <code>Beta</code> | 지원 | Β |
| <code>Gamma</code> | 지원 | Γ |
| <code>Delta</code> | 지원 | Δ |
| <code>Epsilon</code> | 지원 | Ε |
| <code>Zeta</code> | 지원 | Ζ |
| <code>Eta</code> | 지원 | Η |
| <code>Theta</code> | 지원 | Θ |
| <code>Iota</code> | 지원 | Ι |
| <code>Kappa</code> | 지원 | Κ |
| <code>Lambda</code> | 지원 | Λ |
| <code>Mu</code> | 지원 | Μ |
| <code>Nu</code> | 지원 | Ν |
| <code>Xi</code> | 지원 | Ξ |
| <code>Omicron</code> | 지원 | Ο |
| <code>Pi</code> | 지원 | Π |
| <code>Rho</code> | 지원 | Ρ |
| <code>Sigma</code> | 지원 | Σ |
| <code>Tau</code> | 지원 | Τ |
| <code>Upsilon</code> | 지원 | Υ |
| <code>Phi</code> | 지원 | Φ |
| <code>Chi</code> | 지원 | Χ |
| <code>Psi</code> | 지원 | Ψ |
| <code>Omega</code> | 지원 | Ω |
| <code>alpha</code> | 지원 | α |
| <code>beta</code> | 지원 | β |
| <code>gamma</code> | 지원 | γ |
| <code>delta</code> | 지원 | δ |
| <code>epsilon</code> | 지원 | ε |
| <code>zeta</code> | 지원 | ζ |
| <code>eta</code> | 지원 | η |
| <code>theta</code> | 지원 | θ |
| <code>iota</code> | 지원 | ι |
| <code>kappa</code> | 지원 | κ |
| <code>lambda</code> | 지원 | λ |
| <code>mu</code> | 지원 | μ |
| <code>nu</code> | 지원 | ν |
| <code>xi</code> | 지원 | ξ |
| <code>omicron</code> | 지원 | ο |
| <code>pi</code> | 지원 | π |
| <code>rho</code> | 지원 | ρ |
| <code>sigma</code> | 지원 | σ |
| <code>tau</code> | 지원 | τ |
| <code>upsilon</code> | 지원 | υ |
| <code>phi</code> | 지원 | φ |
| <code>chi</code> | 지원 | χ |
| <code>psi</code> | 지원 | ψ |
| <code>omega</code> | 지원 | ω |
| <code>ALEPH</code> | 지원 | ℵ |
| <code>HBAR</code> | 지원 | ℏ |
| <code>IMATH</code> | 지원 | ı |
| <code>JMATH</code> | 지원 | ȷ |
| <code>OHM</code> | 지원 | Ω |
| <code>ELL</code> | 지원 | ℓ |
| <code>LITER</code> | 지원 | ℓ |
| <code>WP</code> | 지원 | ℘ |
| <code>IMAG</code> | 지원 | ℑ |
| <code>ANGSTROM</code> | 지원 | Å |
| <code>vartheta</code> | 지원 | ϑ |
| <code>varpi</code> | 지원 | ϖ |
| <code>varsigma</code> | 지원 | ς |
| <code>varupsilon</code> | 지원 | ϒ |
| <code>varphi</code> | 지원 | φ |
| <code>varepsilon</code> | 지원 | ε |
| <code>CAP</code> | 지원 | ∩ |
| <code>SQCAP</code> | 지원 | ⊓ |
| <code>SQCUP</code> | 지원 | ⊔ |
| <code>OPLUS</code> | 지원 | ⊕ |
| <code>OMINUS</code> | 지원 | ⊖ |
| <code>OTIMES</code> | 지원 | ⊗ |
| <code>ODOT</code> | 지원 | ⊙ |
| <code>OSLASH</code> | 지원 | ⊘ |
| <code>VEE</code> | 지원 | ∨ |
| <code>WEDGE</code> | 지원 | ∧ |
| <code>SUBSET</code> | 지원 | ⊂ |
| <code>SUPSET</code> | 지원 | ⊃ |
| <code>SUBSETEQ</code> | 지원 | ⊆ |
| <code>SUPSETEQ</code> | 지원 | ⊇ |
| <code>IN</code> | 지원 | ∈ |
| <code>OWNS</code> | 지원 | ∋ |
| <code>notin</code> | 지원 | ∉ |
| <code>LEQ</code> | 지원 | ≤ |
| <code>GEQ</code> | 지원 | ≥ |
| <code>SQSUBSET</code> | 지원 | ⊏ |
| <code>SQSUPSET</code> | 지원 | ⊐ |
| <code>SQSUBSETEQ</code> | 지원 | ⊑ |
| <code>SQSUPSETEQ</code> | 지원 | ⊒ |
| <code>&lt;&lt;</code> | 지원 | ≪ |
| <code>&gt;&gt;</code> | 지원 | ≫ |
| <code>LLL</code> | 지원 | ⋘ |
| <code>&gt;&gt;&gt;</code> | 지원 | ⋙ |
| <code>PREC</code> | 지원 | ≺ |
| <code>SUCC</code> | 지원 | ≻ |
| <code>UPLUS</code> | 지원 | ⊎ |
| <code>PLUSMINUS</code> | 지원 | ± |
| <code>MINUSPLUS</code> | 지원 | ∓ |
| <code>times</code> | 지원 | × |
| <code>DIV</code> | 지원 | ÷ |
| <code>DIVIDE</code> | 지원 | ÷ |
| <code>CIRC</code> | 지원 | ∘ |
| <code>BULLET</code> | 지원 | ∙ |
| <code>DEG</code> | 지원 | ° |
| <code>AST</code> | 지원 | ∗ |
| <code>STAR</code> | 지원 | ★ |
| <code>BIGCIRC</code> | 지원 | ◯ |
| <code>EMPTYSET</code> | 지원 | ∅ |
| <code>THEREFORE</code> | 지원 | ∴ |
| <code>BECAUSE</code> | 지원 | ∵ |
| <code>IDENTICAL</code> | 지원(근사) | ∷ |
| <code>EXIST</code> | 지원 | ∃ |
| <code>neq</code> | 지원 | ≠ |
| <code>!=</code> | 지원 | ≠ |
| <code>DOTEQ</code> | 지원 | ≐ |
| <code>image</code> | 지원 | ≒ |
| <code>REIMAGE</code> | 지원 | ≓ |
| <code>SIM</code> | 지원 | ∼ |
| <code>APPROX</code> | 지원 | ≈ |
| <code>SIMEQ</code> | 지원 | ≃ |
| <code>CONG</code> | 지원 | ≅ |
| <code>==</code> | 지원 | ≡ |
| <code>EQUIV</code> | 지원 | ≡ |
| <code>ASYMP</code> | 지원 | ≍ |
| <code>ISO</code> | 지원 | ≎ |
| <code>DIAMOND</code> | 지원 | ⋄ |
| <code>DSUM</code> | 지원 | ∔ |
| <code>FORALL</code> | 지원 | ∀ |
| <code>prime</code> | 지원 | ′ |
| <code>PARTIAL</code> | 지원 | ∂ |
| <code>inf</code> | 지원 | ∞ |
| <code>LNOT</code> | 지원 | ¬ |
| <code>PROPTO</code> | 지원 | ∝ |
| <code>XOR</code> | 지원 | ⊻ |
| <code>TRIANGLED</code> | 지원 | ▽ |
| <code>DAGGER</code> | 지원 | † |
| <code>DDAGGER</code> | 지원 | ‡ |
| <code>larrow</code> | 지원 | ← |
| <code>rarrow</code> | 지원 | → |
| <code>leftarrow</code> | 지원 | ← |
| <code>rightarrow</code> | 지원 | → |
| <code>uparrow</code> | 지원 | ↑ |
| <code>downarrow</code> | 지원 | ↓ |
| <code>LARROW</code> | 지원 | ⇐ |
| <code>RARROW</code> | 지원 | ⇒ |
| <code>LEFTARROW</code> | 지원 | ⇐ |
| <code>RIGHTARROW</code> | 지원 | ⇒ |
| <code>UPARROW</code> | 지원 | ⇑ |
| <code>DOWNARROW</code> | 지원 | ⇓ |
| <code>udarrow</code> | 지원 | ↕ |
| <code>lrarrow</code> | 지원 | ↔ |
| <code>UDARROW</code> | 지원 | ⇕ |
| <code>LRARROW</code> | 지원 | ⇔ |
| <code>nwarrow</code> | 지원 | ↖ |
| <code>searrow</code> | 지원 | ↘ |
| <code>nearrow</code> | 지원 | ↗ |
| <code>swarrow</code> | 지원 | ↙ |
| <code>hookleft</code> | 지원 | ↩ |
| <code>hookright</code> | 지원 | ↪ |
| <code>mapsto</code> | 지원 | ↦ |
| <code>vert</code> | 지원 | &#124; |
| <code>VERT</code> | 지원 | ‖ |
| <code>cdots</code> | 지원 | ⋯ |
| <code>LDOTS</code> | 지원 | … |
| <code>VDOTS</code> | 지원 | ⋮ |
| <code>DDOTS</code> | 지원 | ⋱ |
| <code>TRIANGLE</code> | 지원 | △ |
| <code>ANGLE</code> | 지원 | ∠ |
| <code>MSANGLE</code> | 지원 | ∡ |
| <code>SANGLE</code> | 지원 | ∢ |
| <code>RTANGLE</code> | 지원 | ⦜ |
| <code>VDASH</code> | 지원 | ⊢ |
| <code>HLEFT</code> | 지원 | ⊣ |
| <code>BOT</code> | 지원 | ⊥ |
| <code>TOP</code> | 지원 | ⊤ |
| <code>MODELS</code> | 지원 | ⊨ |
| <code>LAPLACE</code> | 지원 | ℒ |
| <code>CENTIGRADE</code> | 지원 | ℃ |
| <code>FAHRENHEIT</code> | 지원 | ℉ |
| <code>LSLANT</code> | 지원(근사) | ╱ |
| <code>RSLANT</code> | 지원(근사) | ╲ |
| <code>att</code> | 지원 | ※ |
| <code>hund</code> | 지원 | ‰ |
| <code>thou</code> | 지원 | ‱ |
| <code>well</code> | 지원 | # |
| <code>base</code> | 지원(근사) | ⌂ |
| <code>benzene</code> | 지원(근사) | ⌬ |
| <code>-&gt;</code> | 지원 | → |
| <code>&lt;-</code> | 지원 | ← |
| <code>&lt;-&gt;</code> | 지원 | ↔ |
| <code>+-</code> | 지원 | ± |
| <code>-+</code> | 지원 | ∓ |

미등록 역슬래시 명령과 알 수 없는 이름 뒤에 인자 묶음이 온 경우, 짝이 없는 <code>{</code>·<code>}</code>·<code>LEFT</code>·<code>RIGHT</code>와 닫히지 않은 <code>cases</code>, 뜻을 모르는 사설 코드에는 원문 바이트 범위를 반환한다. 뜻을 아는 사설 코드 둘은 유니코드로 바꾼다: 조건부 확률 막대 <code>U+E04D</code>는 <code>|</code>, 닮음 기호 <code>U+F0040</code>은 <code>∽</code>. 짝이 없는 구조 기호는 화면에 찍지 않고 숨긴다. 인자 없이 쓴 일반 낱말은 변수나 텍스트로 해석한다. PDF 표의 사설 글리프는 유니코드와 기하로 나타냈다.
