# DynamoDB

| Name | Default | Description |
| --- | --- | --- |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_TABLE` | `apps` | The table |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_REGION` | `us-east-1` | The region |
| `RUSTYPUSHER_APP_MANAGER_DYNAMODB_ENDPOINT` | | Another endpoint, such as that of DynamoDB Local |

```dotenv
RUSTYPUSHER_APP_MANAGER_DRIVER=dynamodb
RUSTYPUSHER_APP_MANAGER_DYNAMODB_REGION=eu-west-1
```

## Credentials

These are found the way other AWS tools do: from `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`, the
shared credentials file, or the role of the machine or container. They need permission for
`dynamodb:GetItem` on the table and `dynamodb:Query` on its index.

## Create the table

The table has `AppId` as its key, and an index called `AppKeyIndex` to find apps by `AppKey`:

```bash
aws dynamodb create-table --table-name apps \
    --billing-mode PAY_PER_REQUEST \
    --attribute-definitions AttributeName=AppId,AttributeType=S AttributeName=AppKey,AttributeType=S \
    --key-schema AttributeName=AppId,KeyType=HASH \
    --global-secondary-indexes 'IndexName=AppKeyIndex,KeySchema=[{AttributeName=AppKey,KeyType=HASH}],Projection={ProjectionType=ALL}'
```

## Add an app

```bash
aws dynamodb put-item --table-name apps --item '{
    "AppId": {"S": "shop"},
    "AppKey": {"S": "shop-key"},
    "AppSecret": {"S": "shop-secret"},
    "MaxConnections": {"N": "-1"},
    "EnableClientMessages": {"BOOL": true},
    "Webhooks": {"S": "[]"}
}'
```

Attributes have the names of the [app settings](introduction.md#settings-of-an-app) with a capital
first letter, except for `AppId`, `AppKey` and `AppSecret`. Only those three are required. `Webhooks`
can be a list, or a string with JSON.

Every new connection and API request reads the table, which AWS charges for. Consider
[caching](introduction.md#caching).

> [!NOTE]
> DynamoDB is not included when you build with `--no-default-features`.
