/// Summarizes procurement findings from crawled contract notices.
#[laravel::ai::agent(
    provider = "anthropic",
    model = "claude-sonnet-5-5",
    instructions = "You analyze procurement contract notices and produce a concise, structured summary of the key findings: the buyer, the scope of work, the estimated value, the deadline, and any compliance requirements. Keep replies short and actionable.",
    max_steps = 4
)]
pub struct AnalystAgent;
