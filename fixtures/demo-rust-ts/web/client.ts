import { formatResponse } from "./utils";

export interface ApiResult {
  ok: boolean;
  message: string;
}

export function fetchStatus(endpoint: string): ApiResult {
  if (!endpoint.startsWith("/")) {
    return { ok: false, message: "Endpoint harus diawali /" };
  }
  return formatResponse(true, `Connected to ${endpoint}`);
}
