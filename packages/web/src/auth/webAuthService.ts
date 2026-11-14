// OAuth 已随 ZCode 云端账号体系一起退役。这个服务只剩一个本地职责：
// 读取/清理浏览器 localStorage 里历史遗留的凭据（分享落地页的 getAccessToken、
// 登出按钮），不再发起任何 OAuth 跳转，也不再依赖 chat.z.ai / bigmodel.cn。
import { BrowserOAuthCredentialRepo } from "./browserOAuthCredentialRepo.js";

export class WebAuthService {
  private readonly repo: BrowserOAuthCredentialRepo;

  constructor(dependencies: { repo?: BrowserOAuthCredentialRepo } = {}) {
    this.repo = dependencies.repo ?? new BrowserOAuthCredentialRepo();
  }

  getZCodeJwtToken(): string | null {
    return this.repo.loadZCodeJwtToken();
  }

  async logout(): Promise<void> {
    this.repo.clearAll();
  }
}

export function createWebAuthService(): WebAuthService {
  return new WebAuthService();
}
