//! 通用模型配置入口：按 agent 标识分派到各自后端。
//!
//! - `opencode` → `opencode_config`（`~/.config/opencode/opencode.json(c)`）
//! - `pi` / `oh-my-pi` / `omo` → `pi_model_config`（`~/.pi/agent/models.json` /
//!   `~/.omp/agent/models.yml` / `~/.omo/agent/models.json`）
//! - `minimax-code` → `minimax_model_config`（`~/.minimax/config.yaml`）
//!
//! DTO 与 models.dev 目录能力统一放在 `opencode_config`，供各后端共享。

/// 支持可视化模型配置的 agent。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelConfigAgent {
    Opencode,
    Pi,
    OhMyPi,
    Omo,
    MinimaxCode,
}

impl ModelConfigAgent {
    /// 解析前端传入的 agent 标识；`omp` 作为 Oh-My-Pi 的别名接受。
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "opencode" => Ok(Self::Opencode),
            "pi" => Ok(Self::Pi),
            "oh-my-pi" | "omp" => Ok(Self::OhMyPi),
            "omo" => Ok(Self::Omo),
            "minimax-code" => Ok(Self::MinimaxCode),
            other => Err(format!("未知的模型配置 Agent: {other}")),
        }
    }

    /// agents 注册表中的 name（用于 sniff 等）。
    pub fn id(&self) -> &'static str {
        match self {
            Self::Opencode => "opencode",
            Self::Pi => "pi",
            Self::OhMyPi => "oh-my-pi",
            Self::Omo => "omo",
            Self::MinimaxCode => "minimax-code",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_agent_ids() {
        assert_eq!(
            ModelConfigAgent::parse("opencode").unwrap(),
            ModelConfigAgent::Opencode
        );
        assert_eq!(ModelConfigAgent::parse("Pi").unwrap(), ModelConfigAgent::Pi);
        assert_eq!(
            ModelConfigAgent::parse("oh-my-pi").unwrap(),
            ModelConfigAgent::OhMyPi
        );
        assert_eq!(
            ModelConfigAgent::parse("omp").unwrap(),
            ModelConfigAgent::OhMyPi
        );
        assert_eq!(
            ModelConfigAgent::parse("omo").unwrap(),
            ModelConfigAgent::Omo
        );
        assert_eq!(
            ModelConfigAgent::parse("minimax-code").unwrap(),
            ModelConfigAgent::MinimaxCode
        );
        assert_eq!(ModelConfigAgent::MinimaxCode.id(), "minimax-code");
        assert!(ModelConfigAgent::parse("codex").is_err());
    }
}
