#!/usr/bin/env bash
# Hosts dine's CloudFormation template for Connect AWS in a public S3
# bucket of your own, once (and again after a dine upgrade changes the
# template), then tells the fleet's control plane where it is. CloudFormation's
# quick-create links take templates from S3 only.
#
# Usage: scripts/publish-aws-template.sh [REGION]   (default us-east-1)
# Needs: the aws CLI signed in to the account that will hold the bucket,
# and dine on this machine (any machine of the fleet).
#
# The bucket is dine-connect-<account id>-<region>. Only objects named
# dine-aws-*.yaml in it are public; the template holds no secret (dine's CA
# and the one-time code are parameters of each link, not part of it).
set -euo pipefail
cd "$(dirname "$0")/.."
template=crates/dine/src/rolesanywhere/dine-aws.yaml
region="${1:-us-east-1}"
account=$(aws sts get-caller-identity --query Account --output text)
bucket="dine-connect-$account-$region"
key="dine-aws-$(sha256sum "$template" | cut -c1-16).yaml"

if ! aws s3api head-bucket --bucket "$bucket" 2>/dev/null; then
	echo "making the bucket $bucket in $region"
	if [ "$region" = us-east-1 ]; then
		aws s3api create-bucket --bucket "$bucket" --region "$region" >/dev/null
	else
		aws s3api create-bucket --bucket "$bucket" --region "$region" \
			--create-bucket-configuration LocationConstraint="$region" >/dev/null
	fi
fi
# Public through this bucket policy only: no ACL can make anything else public.
aws s3api put-public-access-block --bucket "$bucket" --public-access-block-configuration \
	BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=false,RestrictPublicBuckets=false
aws s3api put-bucket-policy --bucket "$bucket" --policy "{
  \"Version\": \"2012-10-17\",
  \"Statement\": [{
    \"Sid\": \"DineTemplatesArePublic\",
    \"Effect\": \"Allow\",
    \"Principal\": \"*\",
    \"Action\": \"s3:GetObject\",
    \"Resource\": \"arn:aws:s3:::$bucket/dine-aws-*.yaml\"
  }]
}"
aws s3 cp "$template" "s3://$bucket/$key" --region "$region" --content-type text/yaml --only-show-errors
url="https://$bucket.s3.$region.amazonaws.com/$key"
echo "uploaded $url"
dine connect aws-template "$url"
