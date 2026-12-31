/** "Qwen3 4B" and "unsloth" for "hf.co/unsloth/Qwen3-4B-GGUF:Q4_K_M". */
export function modelTitle(name: string) {
  const [, publisher, rest] = name.match(/^(?:hf\.co|huggingface\.co)\/([^/]+)\/([^:]+)/i) ?? [];
  if (!rest) return { title: name, publisher: "" };
  return { title: rest.replace(/-gguf$/i, "").replace(/^[A-Za-z]+_/, "").replaceAll("-", " "), publisher };
}

/** "gpt-oss-120b" for "openai/gpt-oss-120b". */
export const shortModel = (name: string) => name.split("/").at(-1) ?? name;

/** Ollama does not keep the capital letters of every name. */
export const modelName = (name: string) => name.toLowerCase().replace(/^huggingface\.co\//, "hf.co/");
