/** Qwen4 上下文档位定义：tokens 与后端 models::QWEN_CONTEXT_TIERS 一一对应 */
export interface QwenContextTier {
  /** 上下文 tokens 数（启动参数 -c 的值） */
  tokens: number;
  /** 展示用档位标签（如 750K） */
  label: string;
  /** 实测参考速度：提示词处理 tok/s（本机 RTX 4090 24GB、20K 提示词、q8_0 KV 缓存） */
  promptTps: number;
  /** 实测参考速度：生成 tok/s */
  genTps: number;
}

/** 全部可选档位（每 250K 一档，顺序与后端一致，按上下文从小到大） */
export const QWEN_CONTEXT_TIERS: QwenContextTier[] = [
  { tokens: 256000, label: "250K", promptTps: 1126, genTps: 50 },
  { tokens: 512000, label: "500K", promptTps: 662, genTps: 40 },
  { tokens: 768000, label: "750K", promptTps: 552, genTps: 33 },
  { tokens: 1048576, label: "1M", promptTps: 463, genTps: 26 },
];

/** 默认档位（750K），与后端 QWEN_CONTEXT_DEFAULT 保持一致 */
export const QWEN_CONTEXT_DEFAULT = 768000;

/**
 * 按 tokens 数查找对应档位。
 * @param tokens 上下文 tokens 数
 * @returns 匹配到的档位；未匹配时返回 undefined
 */
export function findQwenContextTier(tokens: number): QwenContextTier | undefined {
  return QWEN_CONTEXT_TIERS.find((tier) => tier.tokens === tokens);
}
