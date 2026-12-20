use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Sources {
    #[env("PHILGEPS_LIVE")]
    pub philgeps_live: Option<String>,
    #[env("PHILGEPS_COOKIE")]
    pub philgeps_cookie: Option<String>,
    #[env("REDIS_URL")]
    pub redis_url: Option<String>,
    #[env("EXA_API_KEY")]
    pub exa_key: Option<String>,
    #[env("OPENCODE_API_KEY")]
    pub opencode_key: Option<String>,
    #[env("NVIDIA_API_KEY")]
    pub nvidia_key: Option<String>,
    #[env("OPENAI_API_KEY")]
    pub openai_key: Option<String>,
    #[env("ANTHROPIC_API_KEY")]
    pub anthropic_key: Option<String>,
    #[env("LLM_MODEL")]
    pub llm_model: Option<String>,
}
