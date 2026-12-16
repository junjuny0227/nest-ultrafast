import { NextFunction, Request, Response } from 'express';

const ROBOTS = 'noindex, nofollow';

export function noindex(_req: Request, res: Response, next: NextFunction): void {
  res.setHeader('X-Robots-Tag', ROBOTS);
  next();
}

export const requestTag = (req: Request, res: Response, next: NextFunction) => {
  res.setHeader('X-Mount', `${req.url}|${req.originalUrl}|${req.path}`);
  (req as any).tag = 'mounted';
  next();
};
