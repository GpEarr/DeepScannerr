import { Controller, Get, Post, Param } from '@nestjs/common';
import { Cron } from '@nestjs/schedule';
import { MessagePattern } from '@nestjs/microservices';

@Controller('orders')
export class OrdersController {
  @Get()
  findAll() {
    return [];
  }

  @Post(':id/pay')
  pay(@Param('id') id: string) {}

  @Cron('0 0 * * *')
  nightly() {}

  @MessagePattern('order.created')
  onCreated(data: unknown) {}
}
